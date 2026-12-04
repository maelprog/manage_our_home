//! Pure logic: turn a raw ICS feed body into the event shape Agenda
//! (`events` table) understands. No I/O, no DB — kept separate from
//! `imports.rs` so it can be unit-tested directly (TDD, per root
//! CLAUDE.md), the same split `messages::validate_content` and
//! `stocks::can_modify` use.

use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use icalendar::{Calendar, CalendarComponent, Component, DatePerhapsTime, EventLike};

/// One VEVENT, normalized into the fields Agenda's `events` table stores.
/// Recurring VEVENTs (RRULE) are intentionally *not* expanded here: Google's
/// ICS export already gives each recurrence override its own VEVENT with a
/// RECURRENCE-ID, and expanding the base RRULE ourselves would duplicate
/// Agenda's own `rrule`-based expansion (`src/agenda/recurrence.rs`) for a
/// calendar we don't own writes to — out of scope for a v1 one-way mirror,
/// see docs/v1-scope.md row 9. A plain RRULE VEVENT is imported as a single
/// event using its DTSTART/DTEND (first occurrence only); full recurrence
/// import is a documented v1 limitation, not a bug.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedEvent {
    pub external_uid: String,
    pub title: String,
    pub description: Option<String>,
    pub location: Option<String>,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub all_day: bool,
    pub external_updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ParseError {
    #[error("invalid_ics")]
    InvalidIcs,
}

fn date_to_utc_midnight(date: NaiveDate) -> DateTime<Utc> {
    Utc.from_utc_datetime(&date.and_hms_opt(0, 0, 0).expect("valid midnight"))
}

/// The title an imported event takes when its feed gives none it could show.
const UNTITLED: &str = "(untitled)";

/// The title an imported event is stored under (#372). The import writes
/// `events` directly and never goes through `validate_request`
/// (`agenda/events.rs`), which refuses a blank title since #120: without
/// this, a `SUMMARY:` left empty reached the agenda as an event with no
/// readable name. A feed is not a client that can be told to fix its input,
/// so the event is kept under the same fallback a VEVENT with no `SUMMARY`
/// at all already took — dropping it would lose a real appointment over a
/// missing label. Blank is the API's own test (`str::trim`, U+00A0
/// included); a readable title is stored as the feed wrote it, padding
/// included, as the API stores what it is sent.
fn feed_title(summary: Option<&str>) -> String {
    match summary {
        Some(s) if !s.trim().is_empty() => s.to_string(),
        _ => UNTITLED.to_string(),
    }
}

fn resolve(d: &DatePerhapsTime) -> DateTime<Utc> {
    match d {
        DatePerhapsTime::DateTime(dt) => dt.try_into_utc().unwrap_or_else(Utc::now),
        DatePerhapsTime::Date(date) => date_to_utc_midnight(*date),
    }
}

/// Deepest a feed may nest components, VCALENDAR counting as the first
/// level (#1065, pentest #918). `icalendar`'s parser descends one stack
/// frame per nested `BEGIN:` and a stack overflow ends the whole process,
/// so the depth is bounded before the parser ever sees the feed. A real
/// feed nests three levels (VCALENDAR, VEVENT, VALARM); the bound keeps
/// feeds a thousand levels deep, which parsed before it existed.
pub const MAX_NESTING: usize = 1_024;

/// Stack the parser runs on (#1065). Parsing and dropping a feed at
/// `MAX_NESTING` overflowed 1 MiB and fit in 1.5 MiB, in debug and release
/// builds alike, so 8 MiB leaves a margin over five; its pages are only
/// committed as the parser reaches them.
const PARSE_STACK_BYTES: usize = 8 * 1024 * 1024;

/// A character `icalendar` reads as part of a name (`valid_key_sequence`).
fn is_name_char(c: char) -> bool {
    matches!(c, '.' | ',' | '/' | '_' | '-') || c.is_alphanumeric()
}

/// `line` past `prefix`, matched case-blind as the parser matches `BEGIN:`
/// and `END:`.
fn after_prefix<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    line.get(..prefix.len())
        .filter(|head| head.eq_ignore_ascii_case(prefix))
        .map(|_| &line[prefix.len()..])
}

/// A name: at least one name character, and nothing else.
fn is_name(s: &str) -> bool {
    !s.is_empty() && s.chars().all(is_name_char)
}

/// Whether `line` is a property whose name and parameters all end on it:
/// `NAME(;PARAM=VALUE)*:value`, a parameter value being quoted (`"…"`) or
/// free of `"`, `;` and `:`. In the parser's grammar a quoted value runs
/// to the next `"` and an unquoted one to the next `;` or `:`, across line
/// ends both: a property left open would swallow the lines after it, an
/// `END:` among them included, and the parser would then be deeper than
/// the lines say.
fn is_closed_property(line: &str) -> bool {
    let name_end = line.find(|c| !is_name_char(c)).unwrap_or(line.len());
    if name_end == 0 {
        return false;
    }
    let mut rest = &line[name_end..];
    loop {
        if rest.starts_with(':') {
            return true;
        }
        let Some(param) = rest.strip_prefix(';') else {
            return false;
        };
        let key_end = param.find(|c| !is_name_char(c)).unwrap_or(param.len());
        if key_end == 0 {
            return false;
        }
        let Some(value) = param[key_end..].strip_prefix('=') else {
            return false;
        };
        rest = match value.strip_prefix('"') {
            Some(quoted) => match quoted.find('"') {
                Some(end) => &quoted[end + 1..],
                None => return false,
            },
            None => {
                let end = value.find([';', ':', '"']).unwrap_or(value.len());
                if value[end..].starts_with('"') {
                    return false;
                }
                &value[end..]
            }
        };
    }
}

/// The feed as the parser will read it, refused when it nests deeper than
/// `MAX_NESTING` (#1065). Lines are unfolded first, as the parser does
/// (`icalendar::parser::unfold`), then each must be a `BEGIN:NAME`, an
/// `END:NAME` closing the component last opened, or a property that ends
/// on its own line (`is_closed_property`): every line is then one element
/// to the parser, and its depth is the count kept here. They are rejoined
/// with CRLF, blank ones dropped: a property value runs to the first CRLF
/// in the parser's grammar, so a feed in bare LF with one CRLF further
/// down had a single value swallow every line in between.
fn canonical_feed(body: &str) -> Result<String, ParseError> {
    let unfolded = icalendar::parser::unfold(body);
    let mut open: Vec<&str> = Vec::new();
    let mut feed = String::with_capacity(unfolded.len() + unfolded.len() / 16);
    for line in unfolded.lines() {
        if line.is_empty() {
            continue;
        }
        if let Some(name) = after_prefix(line, "BEGIN:") {
            if !is_name(name) || open.len() == MAX_NESTING {
                return Err(ParseError::InvalidIcs);
            }
            open.push(name);
        } else if let Some(name) = after_prefix(line, "END:") {
            if open.pop() != Some(name) {
                return Err(ParseError::InvalidIcs);
            }
        } else if !is_closed_property(line) {
            return Err(ParseError::InvalidIcs);
        }
        feed.push_str(line);
        feed.push_str("\r\n");
    }
    Ok(feed)
}

/// Parses an ICS feed body into a list of importable events. VEVENTs
/// missing a UID or DTSTART are silently skipped (malformed/unsupported
/// entries shouldn't fail the whole import); `STATUS:CANCELLED` VEVENTs are
/// skipped too, since a one-way mirror should drop cancellations rather
/// than surface them as live events. If the same UID appears more than
/// once in the feed (Google emits one VEVENT per RECURRENCE-ID override),
/// the last occurrence in document order wins.
///
/// The feed is bounded first (`canonical_feed`), then parsed on a thread
/// of its own, `PARSE_STACK_BYTES` deep (#1065): how deep the parser may
/// go no longer depends on the stack `parse_ics` is called from (a tokio
/// worker's is 2 MiB, part of it already in use). The parsed calendar is
/// read and dropped on that thread too — dropping a nested component tree
/// recurses as deep as parsing it did.
pub fn parse_ics(body: &str) -> Result<Vec<ParsedEvent>, ParseError> {
    let feed = canonical_feed(body)?;
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("ics-parse".into())
            .stack_size(PARSE_STACK_BYTES)
            .spawn_scoped(scope, || {
                let calendar: Calendar = feed.parse().map_err(|_| ParseError::InvalidIcs)?;
                Ok(events_of(&calendar))
            })
            .map_err(|_| ParseError::InvalidIcs)?
            .join()
            .map_err(|_| ParseError::InvalidIcs)?
    })
}

/// The importable events of a parsed calendar (see `parse_ics`).
fn events_of(calendar: &Calendar) -> Vec<ParsedEvent> {
    let mut events: Vec<ParsedEvent> = Vec::new();
    for component in calendar.components.iter() {
        let CalendarComponent::Event(event) = component else {
            continue;
        };

        let Some(uid) = event.get_uid() else {
            continue;
        };
        let Some(start) = event.get_start() else {
            continue;
        };
        if matches!(event.get_status(), Some(icalendar::EventStatus::Cancelled)) {
            continue;
        }

        let all_day = matches!(start, DatePerhapsTime::Date(_));
        let starts_at = resolve(&start);
        let ends_at = event
            .get_end()
            .map(|e| resolve(&e))
            .filter(|e| *e >= starts_at)
            .unwrap_or(starts_at);

        let title = feed_title(event.get_summary());
        let description = event.get_description().map(str::to_string);
        let location = event.get_location().map(str::to_string);
        let external_updated_at = event.get_last_modified().or_else(|| event.get_timestamp());

        if let Some(existing) = events.iter_mut().find(|e| e.external_uid == uid) {
            *existing = ParsedEvent {
                external_uid: uid.to_string(),
                title,
                description,
                location,
                starts_at,
                ends_at,
                all_day,
                external_updated_at,
            };
        } else {
            events.push(ParsedEvent {
                external_uid: uid.to_string(),
                title,
                description,
                location,
                starts_at,
                ends_at,
                all_day,
                external_updated_at,
            });
        }
    }

    events
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIMPLE_EVENT: &str = "\
BEGIN:VCALENDAR
VERSION:2.0
PRODID:-//Google Inc//Google Calendar 70.9054//EN
BEGIN:VEVENT
UID:abc-123@google.com
DTSTAMP:20260101T090000Z
DTSTART:20260115T140000Z
DTEND:20260115T150000Z
SUMMARY:Dentist
DESCRIPTION:Yearly checkup
LOCATION:123 Main St
LAST-MODIFIED:20260102T090000Z
END:VEVENT
END:VCALENDAR
";

    #[test]
    fn parses_a_simple_timed_event() {
        let events = parse_ics(SIMPLE_EVENT).unwrap();
        assert_eq!(events.len(), 1);
        let e = &events[0];
        assert_eq!(e.external_uid, "abc-123@google.com");
        assert_eq!(e.title, "Dentist");
        assert_eq!(e.description.as_deref(), Some("Yearly checkup"));
        assert_eq!(e.location.as_deref(), Some("123 Main St"));
        assert!(!e.all_day);
        assert_eq!(
            e.starts_at,
            Utc.with_ymd_and_hms(2026, 1, 15, 14, 0, 0).unwrap()
        );
        assert_eq!(
            e.ends_at,
            Utc.with_ymd_and_hms(2026, 1, 15, 15, 0, 0).unwrap()
        );
        assert_eq!(
            e.external_updated_at,
            Some(Utc.with_ymd_and_hms(2026, 1, 2, 9, 0, 0).unwrap())
        );
    }

    #[test]
    fn parses_an_all_day_event() {
        let ics = "\
BEGIN:VCALENDAR
VERSION:2.0
BEGIN:VEVENT
UID:allday-1@google.com
DTSTAMP:20260101T090000Z
DTSTART;VALUE=DATE:20260220
DTEND;VALUE=DATE:20260221
SUMMARY:Birthday
END:VEVENT
END:VCALENDAR
";
        let events = parse_ics(ics).unwrap();
        assert_eq!(events.len(), 1);
        assert!(events[0].all_day);
        assert_eq!(
            events[0].starts_at,
            Utc.with_ymd_and_hms(2026, 2, 20, 0, 0, 0).unwrap()
        );
    }

    #[test]
    fn skips_events_missing_uid_or_dtstart() {
        let ics = "\
BEGIN:VCALENDAR
VERSION:2.0
BEGIN:VEVENT
DTSTAMP:20260101T090000Z
DTSTART:20260115T140000Z
SUMMARY:No UID
END:VEVENT
BEGIN:VEVENT
UID:no-start@google.com
DTSTAMP:20260101T090000Z
SUMMARY:No start
END:VEVENT
END:VCALENDAR
";
        let events = parse_ics(ics).unwrap();
        assert!(events.is_empty());
    }

    #[test]
    fn skips_cancelled_events() {
        let ics = "\
BEGIN:VCALENDAR
VERSION:2.0
BEGIN:VEVENT
UID:cancelled-1@google.com
DTSTAMP:20260101T090000Z
DTSTART:20260115T140000Z
SUMMARY:Cancelled meeting
STATUS:CANCELLED
END:VEVENT
END:VCALENDAR
";
        let events = parse_ics(ics).unwrap();
        assert!(events.is_empty());
    }

    #[test]
    fn later_vevent_with_same_uid_overrides_earlier_one() {
        let ics = "\
BEGIN:VCALENDAR
VERSION:2.0
BEGIN:VEVENT
UID:recurring-1@google.com
DTSTAMP:20260101T090000Z
DTSTART:20260115T140000Z
DTEND:20260115T150000Z
SUMMARY:Weekly sync
END:VEVENT
BEGIN:VEVENT
UID:recurring-1@google.com
DTSTAMP:20260101T090000Z
DTSTART:20260122T140000Z
DTEND:20260122T150000Z
SUMMARY:Weekly sync (moved)
END:VEVENT
END:VCALENDAR
";
        let events = parse_ics(ics).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].title, "Weekly sync (moved)");
        assert_eq!(
            events[0].starts_at,
            Utc.with_ymd_and_hms(2026, 1, 22, 14, 0, 0).unwrap()
        );
    }

    #[test]
    fn defaults_title_when_summary_missing() {
        let ics = "\
BEGIN:VCALENDAR
VERSION:2.0
BEGIN:VEVENT
UID:no-summary@google.com
DTSTAMP:20260101T090000Z
DTSTART:20260115T140000Z
END:VEVENT
END:VCALENDAR
";
        let events = parse_ics(ics).unwrap();
        assert_eq!(events[0].title, UNTITLED);
        // No DTEND: ends_at falls back to starts_at rather than erroring.
        assert_eq!(events[0].ends_at, events[0].starts_at);
    }

    // -- feed_title (#372) --------------------------------------------------

    #[test]
    fn a_missing_summary_takes_the_fallback_title() {
        assert_eq!(feed_title(None), UNTITLED);
    }

    #[test]
    fn an_empty_summary_takes_the_fallback_title() {
        assert_eq!(feed_title(Some("")), UNTITLED);
    }

    #[test]
    fn a_summary_of_spaces_takes_the_fallback_title() {
        assert_eq!(feed_title(Some("  \t ")), UNTITLED);
    }

    /// Same `str::trim` as `validate_request` (`agenda/events.rs`), which
    /// drops U+00A0 too: the import lets through exactly the titles the API
    /// takes.
    #[test]
    fn a_summary_of_non_breaking_spaces_takes_the_fallback_title() {
        assert_eq!(feed_title(Some("\u{00a0}\u{00a0}")), UNTITLED);
    }

    /// The API stores a padded title as sent; so does the import.
    #[test]
    fn a_readable_summary_is_kept_as_the_feed_wrote_it() {
        assert_eq!(feed_title(Some("  Anniversaire  ")), "  Anniversaire  ");
    }

    /// The blanks are escaped (`\x20`, `\u{00a0}`): written out, trailing
    /// whitespace in this literal is the first thing an editor strips.
    #[test]
    fn a_blank_summary_in_a_feed_is_imported_under_the_fallback_title() {
        let ics = "\
BEGIN:VCALENDAR
VERSION:2.0
BEGIN:VEVENT
UID:spaces-summary@google.com
DTSTAMP:20260101T090000Z
DTSTART:20260115T140000Z
SUMMARY:\x20\x20\x20
END:VEVENT
BEGIN:VEVENT
UID:nbsp-summary@google.com
DTSTAMP:20260101T090000Z
DTSTART:20260116T140000Z
SUMMARY:\u{00a0}\u{00a0}
END:VEVENT
BEGIN:VEVENT
UID:empty-summary@google.com
DTSTAMP:20260101T090000Z
DTSTART:20260117T140000Z
SUMMARY:
END:VEVENT
END:VCALENDAR
";
        let events = parse_ics(ics).unwrap();
        assert_eq!(events.len(), 3);
        assert!(events.iter().all(|e| e.title == UNTITLED), "{events:?}");
    }

    #[test]
    fn rejects_garbage_input() {
        assert_eq!(parse_ics("not an ics file"), Err(ParseError::InvalidIcs));
    }

    // -- nesting bound (#1065, pentest #918) --------------------------------

    /// `depth` components opened inside one another under a VCALENDAR, then
    /// all closed: a feed `icalendar`'s parser takes, one stack frame deeper
    /// per level.
    fn nested(depth: usize) -> String {
        let mut s = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n");
        for i in 0..depth {
            s.push_str(&format!(
                "BEGIN:VEVENT\r\nUID:nested-{i}\r\nDTSTART:20261127T090000Z\r\n"
            ));
        }
        s.push_str(&"END:VEVENT\r\n".repeat(depth));
        s.push_str("END:VCALENDAR\r\n");
        s
    }

    /// The parser descends one stack frame per nested `BEGIN:`, and a stack
    /// overflow ends the whole process — there is no panic to catch. The
    /// test therefore runs itself again in a child process, on a 2 MiB
    /// thread (a tokio worker's stack, where `trigger_calendar_import` used
    /// to parse), and requires the child to end normally.
    #[test]
    fn pentest_918_a_nested_feed_does_not_abort_the_process() {
        const CHILD: &str = "PENTEST_918_NESTED_CHILD";
        if std::env::var_os(CHILD).is_some() {
            let feed = format!("BEGIN:VCALENDAR\r\n{}", "BEGIN:VEVENT\r\n".repeat(3000));
            std::thread::Builder::new()
                .stack_size(2 * 1024 * 1024)
                .spawn(move || {
                    let _ = parse_ics(&feed);
                })
                .unwrap()
                .join()
                .unwrap();
            return;
        }
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "google_calendar::parse::tests::pentest_918_a_nested_feed_does_not_abort_the_process",
                "--test-threads=1",
            ])
            .env(CHILD, "1")
            .status()
            .unwrap();
        assert!(
            status.success(),
            "3 000 nested BEGIN lines (42 KB) aborted the process: {status}"
        );
    }

    #[test]
    fn a_feed_nested_a_hundred_thousand_levels_deep_is_refused() {
        let feed = format!("BEGIN:VCALENDAR\r\n{}", "BEGIN:VEVENT\r\n".repeat(100_000));
        assert_eq!(canonical_feed(&feed), Err(ParseError::InvalidIcs));
        assert_eq!(parse_ics(&feed), Err(ParseError::InvalidIcs));
    }

    /// VCALENDAR counts as the first level.
    #[test]
    fn nesting_is_kept_up_to_the_bound_and_refused_past_it() {
        assert!(canonical_feed(&nested(MAX_NESTING - 1)).is_ok());
        assert_eq!(
            canonical_feed(&nested(MAX_NESTING)),
            Err(ParseError::InvalidIcs)
        );
    }

    #[test]
    fn a_feed_nested_a_thousand_levels_deep_still_parses() {
        let events = parse_ics(&nested(1_000)).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].external_uid, "nested-0");
    }

    /// The parser runs on a stack of its own, not the caller's: a feed at
    /// the bound parses from a thread far smaller than a tokio worker's.
    /// Were it parsed on the caller's stack, the overflow would end the
    /// test process.
    #[test]
    fn a_feed_at_the_bound_parses_off_the_caller_s_stack() {
        let feed = nested(MAX_NESTING - 1);
        std::thread::Builder::new()
            .stack_size(128 * 1024)
            .spawn(move || assert_eq!(parse_ics(&feed).map(|e| e.len()), Ok(1)))
            .unwrap()
            .join()
            .unwrap();
    }

    /// A quoted parameter value runs to the next `"` in `icalendar`'s
    /// grammar, across line ends: the `END:` lines inside it are no ends to
    /// the parser. A count that took them for ends would let the parser
    /// nest as deep as it likes.
    #[test]
    fn an_end_hidden_in_a_quoted_parameter_is_refused() {
        let level = "BEGIN:VEVENT\r\nX-A;P=\"\r\nEND:VEVENT\r\n\":v\r\n";
        let feed = format!("BEGIN:VCALENDAR\r\n{}", level.repeat(3));
        assert_eq!(canonical_feed(&feed), Err(ParseError::InvalidIcs));
    }

    /// The same, with a `:` after the open quote on its line: a line that
    /// merely holds a `:` is not closed yet — the `:` sits inside the
    /// quoted value, which the parser runs on to the `"` two lines down.
    #[test]
    fn a_colon_inside_an_open_quoted_parameter_does_not_close_it() {
        let level = "BEGIN:VEVENT\r\nX-A;P=\"a:b\r\nEND:VEVENT\r\nY\";Q=x:v\r\n";
        let feed = format!("BEGIN:VCALENDAR\r\n{}", level.repeat(3));
        assert_eq!(canonical_feed(&feed), Err(ParseError::InvalidIcs));
    }

    /// The parser matches `BEGIN:` and `END:` case-blind: a lowercase
    /// `begin:` opens a level as surely as an uppercase one.
    #[test]
    fn a_lowercase_begin_counts_as_a_level() {
        let feed = format!(
            "BEGIN:VCALENDAR\r\n{}",
            "begin:VEVENT\r\n".repeat(MAX_NESTING)
        );
        assert_eq!(canonical_feed(&feed), Err(ParseError::InvalidIcs));
    }

    #[test]
    fn a_lowercase_end_closes_its_component() {
        let feed = "BEGIN:VCALENDAR\r\nbegin:VEVENT\r\nend:VEVENT\r\nEND:VCALENDAR\r\n";
        assert_eq!(canonical_feed(feed), Ok(feed.to_string()));
    }

    /// A folded property is kept, unfolded, its value whole again.
    #[test]
    fn a_folded_property_is_kept_and_its_value_rejoined() {
        let ics = "\
BEGIN:VCALENDAR\r
BEGIN:VEVENT\r
UID:folded@google.com\r
DTSTART:20260115T140000Z\r
SUMMARY:Rendez-vous chez\r
  le dentiste\r
END:VEVENT\r
END:VCALENDAR\r
";
        assert_eq!(canonical_feed(ics), Ok(ics.replace("\r\n  le", " le")));
        assert_eq!(
            parse_ics(ics).unwrap()[0].title,
            "Rendez-vous chez le dentiste"
        );
    }

    /// Same trick with an unquoted value: it runs to the next `;` or `:`.
    #[test]
    fn a_parameter_left_open_at_the_end_of_its_line_is_refused() {
        let feed = "BEGIN:VCALENDAR\r\nX-A;P=v\r\nEND:VCALENDAR\r\n";
        assert_eq!(canonical_feed(feed), Err(ParseError::InvalidIcs));
    }

    #[test]
    fn a_property_without_a_value_separator_is_refused() {
        let feed = "BEGIN:VCALENDAR\r\nVERSION\r\nEND:VCALENDAR\r\n";
        assert_eq!(canonical_feed(feed), Err(ParseError::InvalidIcs));
    }

    #[test]
    fn an_end_that_closes_another_component_is_refused() {
        let feed = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nEND:VCALENDAR\r\n";
        assert_eq!(canonical_feed(feed), Err(ParseError::InvalidIcs));
    }

    /// Folding is undone first, as the parser does: a `BEGIN:` split over
    /// two lines still opens a level.
    #[test]
    fn a_folded_begin_still_counts_as_a_level() {
        let feed = format!(
            "BEGIN:VCALENDAR\r\n{}",
            "BEG\r\n IN:VEVENT\r\n".repeat(MAX_NESTING)
        );
        assert_eq!(canonical_feed(&feed), Err(ParseError::InvalidIcs));
    }

    /// A value runs to the first CRLF in the parser's grammar, so with bare
    /// LF lines and a CRLF further down one value swallowed every line in
    /// between. Lines are rejoined with CRLF before parsing.
    #[test]
    fn lf_and_crlf_lines_give_the_same_feed() {
        let crlf = SIMPLE_EVENT.replace('\n', "\r\n");
        assert_eq!(canonical_feed(SIMPLE_EVENT), Ok(crlf.clone()));
        assert_eq!(canonical_feed(&crlf), Ok(crlf));
    }

    /// The parameter shapes a Google feed carries are kept.
    #[test]
    fn quoted_and_unquoted_parameters_are_kept() {
        let ics = "\
BEGIN:VCALENDAR\r
BEGIN:VEVENT\r
UID:params@google.com\r
DTSTART;TZID=Europe/Paris:20260115T140000\r
ATTENDEE;CUTYPE=INDIVIDUAL;CN=\"Doe; Jane: x\";X-NUM-GUESTS=0:mailto:j@example.test\r
ORGANIZER;CN=Jane Doe:mailto:j@example.test\r
SUMMARY:Point\r
END:VEVENT\r
END:VCALENDAR\r
";
        assert_eq!(canonical_feed(ics), Ok(ics.to_string()));
        assert_eq!(parse_ics(ics).unwrap().len(), 1);
    }
}
