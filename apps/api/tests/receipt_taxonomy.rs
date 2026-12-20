//! How many receipt labels find their category, and at what cost in wrong
//! ones (#1129): a bench over the hand-labelled
//! `tests/fixtures/receipts/taxonomy-labels.tsv`, read by
//! `docs/receipt-taxonomy-evaluation.md`.
//!
//! Four ways are measured on the same labels:
//!
//! 1. **base**: `receipts::recognise::recognise` without its suggestions
//!    (`Exact`, `Alias`, `Approximate`);
//! 2. **wider**: when the base gives no category, the label's words matched
//!    in any order against the taxonomy's names. `recognise`'s own
//!    `Suggestion` (#1138: way 2a, a name of `SUGGESTION_MIN_WORDS` words at
//!    least) is in production, and `recognise` as a whole, by confidence, is
//!    frozen in `BASELINE`: the test fails when a count moves, either way.
//!    The rest is an experiment, not used in production: way 2a without
//!    that minimum, a word that is not a word of the names read as a
//!    truncation or a one-letter typo of one, then with abbreviations drawn
//!    from the labels themselves (in-sample);
//! 3. **shelf life**: what `stocks::shelf_life` would propose from the
//!    category each way gives;
//! 4. **Open Food Facts search**: the categories of the first hit Open Food
//!    Facts' text search gave for the label, read from
//!    `taxonomy-off-search.tsv` (written by `data/measure_off_search.py`,
//!    by hand: the tests never call Open Food Facts).
//!
//! `cargo test -p manage_our_home --test receipt_taxonomy -- --nocapture`
//! prints the tables.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;

use manage_our_home::receipts::recognise::{recognise, Confidence};
use manage_our_home::recipes::taxonomy::{normalize, taxonomy, TagId, Taxonomy};
use manage_our_home::stocks::shelf_life::default_shelf_life;

const GOLD: &str = include_str!("fixtures/receipts/taxonomy-labels.tsv");
const OFF_SEARCH: &str = include_str!("fixtures/receipts/taxonomy-off-search.tsv");
const TAXONOMY_GZ: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/data/off-categories-fr.tsv.gz"
));
const ALIASES: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/data/ingredient-aliases-fr.tsv"
));

// -- scoring ------------------------------------------------------------

/// A label of the gold set and the categories it is; none for a label that
/// is no category of the taxonomy.
#[derive(Debug, Clone, PartialEq)]
struct GoldLabel {
    label: String,
    source: String,
    accepted: Vec<TagId>,
}

/// Reads the gold set: `<label> TAB <source> TAB <tags>`, `<tags>` the
/// categories separated by `|`, or `-`; `#` for comments. A line with
/// another number of fields, an empty field, a tag the taxonomy lacks or a
/// label listed twice is an error naming its line (from 1).
fn parse_gold(t: &Taxonomy, tsv: &str) -> Result<Vec<GoldLabel>, String> {
    let mut gold: Vec<GoldLabel> = Vec::new();
    for (i, line) in tsv.lines().enumerate() {
        let no = i + 1;
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let [label, source, tags] = fields[..] else {
            return Err(format!("line {no}: {} fields, not 3", fields.len()));
        };
        if label.is_empty() || source.is_empty() || tags.is_empty() {
            return Err(format!("line {no}: an empty field"));
        }
        let accepted = if tags == "-" {
            Vec::new()
        } else {
            tags.split('|')
                .map(|id| t.tag(id).ok_or(format!("line {no}: no category {id:?}")))
                .collect::<Result<_, _>>()?
        };
        if gold.iter().any(|g| g.label == label) {
            return Err(format!("line {no}: {label:?} listed twice"));
        }
        gold.push(GoldLabel {
            label: label.to_owned(),
            source: source.to_owned(),
            accepted,
        });
    }
    Ok(gold)
}

/// How a category given to a label compares with the gold set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Verdict {
    /// One of the label's categories.
    Exact,
    /// An ancestor of one of them: right, broader.
    Broader,
    /// Any other category, or a category for a label that is none: a
    /// false positive.
    Wrong,
    /// No category for a label that has one.
    Missed,
    /// No category for a label that is none.
    RightlyNone,
}

fn judge(t: &Taxonomy, accepted: &[TagId], given: Option<TagId>) -> Verdict {
    match given {
        None if accepted.is_empty() => Verdict::RightlyNone,
        None => Verdict::Missed,
        Some(tag) if accepted.contains(&tag) => Verdict::Exact,
        Some(tag) if accepted.iter().any(|&a| t.satisfies(a, tag)) => Verdict::Broader,
        Some(_) => Verdict::Wrong,
    }
}

/// The verdicts of a way, counted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Counts {
    exact: usize,
    broader: usize,
    wrong: usize,
    missed: usize,
    rightly_none: usize,
}

impl Counts {
    fn add(&mut self, v: Verdict) {
        *match v {
            Verdict::Exact => &mut self.exact,
            Verdict::Broader => &mut self.broader,
            Verdict::Wrong => &mut self.wrong,
            Verdict::Missed => &mut self.missed,
            Verdict::RightlyNone => &mut self.rightly_none,
        } += 1;
    }

    fn labels(&self) -> usize {
        self.exact + self.broader + self.wrong + self.missed + self.rightly_none
    }

    /// Labels given a category, right or wrong.
    fn attached(&self) -> usize {
        self.exact + self.broader + self.wrong
    }
}

/// Of the categories in `tags` (an Open Food Facts product's
/// `categories_tags`, its categories and their ancestors), the deepest one
/// the taxonomy has: the one with the most ancestors; on a tie, the first
/// listed.
fn deepest_known(t: &Taxonomy, tags: &[&str]) -> Option<TagId> {
    let mut best: Option<(usize, TagId)> = None;
    for tag in tags.iter().filter_map(|id| t.tag(id)) {
        let depth = t.ancestors_or_self(tag).len();
        if best.is_none_or(|(d, _)| depth > d) {
            best = Some((depth, tag));
        }
    }
    best.map(|(_, tag)| tag)
}

// -- way 2: the wider match ----------------------------------------------

/// Whether `a` and `b` are at most one edit apart (a letter inserted,
/// deleted, replaced, or two neighbours swapped).
fn within_one_edit(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (short, long) = if a.len() <= b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    if long.len() - short.len() > 1 {
        return false;
    }
    let first = short
        .iter()
        .zip(long.iter())
        .take_while(|(x, y)| x == y)
        .count();
    if first == short.len() {
        return true; // equal, or one letter added at the end
    }
    if short.len() == long.len() {
        // Replaced, or swapped with the next one.
        short[first + 1..] == long[first + 1..]
            || (first + 1 < short.len()
                && short[first] == long[first + 1]
                && short[first + 1] == long[first]
                && short[first + 2..] == long[first + 2..])
    } else {
        short[first..] == long[first + 1..]
    }
}

/// The tag of a set of candidates: the only one, or the one every other
/// descends from; else none.
fn resolve(t: &Taxonomy, tags: &[TagId]) -> Option<TagId> {
    tags.iter()
        .copied()
        .find(|&root| tags.iter().all(|&other| t.satisfies(other, root)))
}

/// Every French name of the taxonomy and of its aliases, as words
/// (`normalize`, accents folded), with its tag.
struct Names {
    names: Vec<(TagId, Vec<String>)>,
    vocabulary: Vec<String>,
    known: HashSet<String>,
}

impl Names {
    fn new(t: &Taxonomy, tsv: &str, aliases: &str) -> Names {
        let mut names = Vec::new();
        let mut known = HashSet::new();
        let rows = tsv
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|l| {
                let mut f = l.splitn(3, '\t');
                let id = f.next()?;
                f.next()?;
                Some((id, f.next().unwrap_or("")))
            });
        let alias_rows = aliases
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .filter_map(|l| l.split_once('\t').map(|(name, id)| (id.trim(), name)));
        for (id, field) in rows.chain(alias_rows) {
            let Some(tag) = t.tag(id) else { continue };
            for name in field.split('|') {
                let words: Vec<String> = normalize(name, true)
                    .split(' ')
                    .filter(|w| !w.is_empty())
                    .map(str::to_owned)
                    .collect();
                if !words.is_empty() {
                    known.extend(words.iter().cloned());
                    names.push((tag, words));
                }
            }
        }
        let mut vocabulary: Vec<String> = known.iter().cloned().collect();
        vocabulary.sort();
        Names {
            names,
            vocabulary,
            known,
        }
    }

    /// The words of the names a label word may stand for: itself when it
    /// is one; with `fuzzy`, else the words it is a truncation of (three
    /// letters at least) and those one edit away (five letters at least).
    fn candidates(&self, word: &str, fuzzy: bool) -> HashSet<String> {
        if self.known.contains(word) {
            return HashSet::from([word.to_owned()]);
        }
        if !fuzzy || word.chars().any(|c| c.is_ascii_digit()) {
            return HashSet::new();
        }
        let len = word.chars().count();
        self.vocabulary
            .iter()
            .filter(|v| (len >= 3 && v.starts_with(word)) || (len >= 5 && within_one_edit(word, v)))
            .cloned()
            .collect()
    }

    /// The category of the names whose every word one word of the label
    /// stands for, in any order, each label word used once: of those with
    /// the most words, their tag when [`resolve`] finds one.
    fn suggest(&self, t: &Taxonomy, words: &[String], fuzzy: bool) -> Option<TagId> {
        let candidates: Vec<HashSet<String>> =
            words.iter().map(|w| self.candidates(w, fuzzy)).collect();
        let mut best = 0;
        let mut tags = Vec::new();
        for (tag, name) in &self.names {
            if name.len() < best || !covers(name, &candidates) {
                continue;
            }
            if name.len() > best {
                best = name.len();
                tags.clear();
            }
            tags.push(*tag);
        }
        resolve(t, &tags)
    }
}

/// Whether each word of `name` is one a distinct label word may stand for.
fn covers(name: &[String], candidates: &[HashSet<String>]) -> bool {
    fn assign(name: &[String], candidates: &[HashSet<String>], used: &mut Vec<bool>) -> bool {
        let Some((word, rest)) = name.split_first() else {
            return true;
        };
        for (i, c) in candidates.iter().enumerate() {
            if !used[i] && c.contains(word) {
                used[i] = true;
                if assign(rest, candidates, used) {
                    return true;
                }
                used[i] = false;
            }
        }
        false
    }
    assign(name, candidates, &mut vec![false; candidates.len()])
}

/// Abbreviations read off the labels of the gold set themselves, that
/// `data/receipt-abbreviations-fr.tsv` lacks: what extending that table
/// from the labels observed would bring — an upper bound, measured on the
/// labels it was drawn from.
const IN_SAMPLE_ABBREVIATIONS: &[(&str, &str)] = &[
    ("buff", "bufflonne"),
    ("mozzare", "mozzarella"),
    ("monst", "monster"),
    ("dx", "doux"),
    ("nrj", "energisante"),
    ("sourc", "source"),
    ("gaz", "gazeuse"),
    ("vanill", "vanille"),
    ("choco", "chocolat"),
    ("noiset", "noisette"),
    ("epin", "epinard"),
    ("po", "porc"),
    ("liquid", "liquide"),
];

/// The words of a label as way 2 reads them: the name `recognise` gives
/// (abbreviations spelled out, quantity gone), read as a name is, without
/// its words that hold a digit; with `in_sample`, the abbreviations of
/// [`IN_SAMPLE_ABBREVIATIONS`] spelled out too.
fn label_words(label: &str, in_sample: bool) -> Vec<String> {
    normalize(&recognise(label).name, true)
        .split(' ')
        .filter(|w| !w.is_empty() && !w.chars().any(|c| c.is_ascii_digit()))
        .flat_map(|w| {
            let spelled = in_sample
                .then(|| IN_SAMPLE_ABBREVIATIONS.iter().find(|(a, _)| *a == w))
                .flatten()
                .map_or(w, |(_, m)| *m);
            // Read alone, a word may normalize to nothing (`l` of `l'ail`).
            normalize(spelled, true)
                .split(' ')
                .filter(|w| !w.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect()
}

// -- the bench ----------------------------------------------------------

/// The counts per confidence of `recognise`, frozen: `(level,
/// exact, broader, wrong, missed, rightly none)`.
const BASELINE: &[(&str, Counts)] = &[
    (
        "Alias",
        Counts {
            exact: 1,
            broader: 0,
            wrong: 0,
            missed: 0,
            rightly_none: 0,
        },
    ),
    (
        "Approximate",
        Counts {
            exact: 4,
            broader: 2,
            wrong: 1,
            missed: 0,
            rightly_none: 0,
        },
    ),
    (
        "Exact",
        Counts {
            exact: 13,
            broader: 0,
            wrong: 0,
            missed: 0,
            rightly_none: 0,
        },
    ),
    (
        "None",
        Counts {
            exact: 0,
            broader: 0,
            wrong: 0,
            missed: 17,
            rightly_none: 14,
        },
    ),
    (
        "Suggestion",
        Counts {
            exact: 6,
            broader: 2,
            wrong: 1,
            missed: 0,
            rightly_none: 0,
        },
    ),
];

fn level(c: Confidence) -> &'static str {
    match c {
        Confidence::Exact => "Exact",
        Confidence::Alias => "Alias",
        Confidence::Approximate => "Approximate",
        Confidence::Suggestion => "Suggestion",
        Confidence::None => "None",
    }
}

fn row(name: &str, c: &Counts) -> String {
    let n = c.labels();
    let pct = |k: usize| 100.0 * k as f64 / n as f64;
    format!(
        "{name:<34} {:>3} {:>8} {:>5} {:>7} {:>5} {:>6} {:>5}   attached {:>5.1} %  wrong {:>5.1} %",
        n,
        c.attached(),
        c.exact,
        c.broader,
        c.wrong,
        c.missed,
        c.rightly_none,
        pct(c.attached()),
        pct(c.wrong)
    )
}

fn header() -> String {
    format!(
        "{:<34} {:>3} {:>8} {:>5} {:>7} {:>5} {:>6} {:>5}",
        "way", "n", "attached", "exact", "broader", "wrong", "missed", "none"
    )
}

/// The OFF search file: per label, the categories of each query.
fn off_search() -> HashMap<(String, String), Vec<String>> {
    OFF_SEARCH
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            assert_eq!(f.len(), 4, "taxonomy-off-search.tsv: {l:?}");
            let tags = match f[3] {
                "-" => Vec::new(),
                tags => tags.split(',').map(str::to_owned).collect(),
            };
            ((f[0].to_owned(), f[1].to_owned()), tags)
        })
        .collect()
}

#[test]
fn receipt_labels_find_their_category() {
    let t = taxonomy();
    let gold = parse_gold(t, GOLD).unwrap();
    assert!(gold.len() >= 60, "{} labels", gold.len());
    let mut tsv = String::new();
    flate2::read::GzDecoder::new(TAXONOMY_GZ)
        .read_to_string(&mut tsv)
        .unwrap();
    let names = Names::new(t, &tsv, ALIASES);
    let off = off_search();

    let mut base_by_level: BTreeMap<&str, Counts> = BTreeMap::new();
    let mut ways: BTreeMap<&str, Counts> = BTreeMap::new();
    // Way 2's suggestions alone: the labels the base left without one.
    let mut suggestions: BTreeMap<&str, Counts> = BTreeMap::new();
    let mut shelf: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    let mut detail = Vec::new();
    // The ways in the order of the per-label columns.
    let mut columns: Vec<&str> = Vec::new();
    for g in &gold {
        let r = recognise(&g.label);
        let base = r
            .category
            .filter(|_| r.confidence != Confidence::Suggestion);
        base_by_level
            .entry(level(r.confidence))
            .or_default()
            .add(judge(t, &g.accepted, r.category));
        let wider = |fuzzy: bool, in_sample: bool| {
            base.or_else(|| names.suggest(t, &label_words(&g.label, in_sample), fuzzy))
        };
        let off_tag = |query: &str| {
            let tags = off
                .get(&(g.label.clone(), query.to_owned()))
                .unwrap_or_else(|| panic!("{:?}: not in taxonomy-off-search.tsv", g.label));
            deepest_known(t, &tags.iter().map(String::as_str).collect::<Vec<_>>())
        };
        let given: [(&str, Option<TagId>); 9] = [
            ("1 base", base),
            ("2a recognise, Suggestion", r.category),
            ("2a any order, no minimum", wider(false, false)),
            ("2b any order + fuzzy", wider(true, false)),
            ("2c 2b + in-sample abbreviations", wider(true, true)),
            ("4a OFF search, printed", off_tag("printed")),
            ("4a OFF search, no quantity", off_tag("no-quantity")),
            (
                "4a base, else OFF (no quantity)",
                base.or(off_tag("no-quantity")),
            ),
            ("gold (first category)", g.accepted.first().copied()),
        ];
        if columns.is_empty() {
            columns = given.iter().map(|(way, _)| *way).collect();
        }
        let mut line = format!("{:<42}", g.label);
        for (way, tag) in given {
            let verdict = judge(t, &g.accepted, tag);
            ways.entry(way).or_default().add(verdict);
            if base.is_none() && way.starts_with('2') {
                suggestions.entry(way).or_default().add(verdict);
            }
            // Way 3: a shelf life proposed, and the gold's own.
            let life = |tag: Option<TagId>| {
                tag.and_then(|tag| {
                    let tags: Vec<String> = t
                        .ancestors_or_self(tag)
                        .into_iter()
                        .map(|a| t.id(a).to_owned())
                        .collect();
                    default_shelf_life(&tags).map(|s| s.days)
                })
            };
            let proposed = life(tag);
            let entry = shelf.entry(way).or_default();
            if proposed.is_some() {
                entry.0 += 1;
                if proposed == life(g.accepted.first().copied()) {
                    entry.1 += 1;
                }
            }
            line.push_str(&format!(
                " {}",
                match verdict {
                    Verdict::Exact => "=",
                    Verdict::Broader => "^",
                    Verdict::Wrong => "X",
                    Verdict::Missed => ".",
                    Verdict::RightlyNone => "-",
                }
            ));
            if way == "2b any order + fuzzy" || way.starts_with("4a OFF search, no") {
                line.push_str(&format!("[{}]", tag.map_or("", |tag| t.id(tag))));
            }
        }
        detail.push(line);
    }

    println!("labels: {} (taxonomy-labels.tsv)", gold.len());
    println!("\n{}", header());
    for (way, c) in &ways {
        println!("{}", row(way, c));
    }
    println!("\nway 2, suggestions on the labels the base leaves without a category:");
    for (way, c) in &suggestions {
        println!("{}", row(way, c));
    }
    println!("\nway 1, by confidence of `recognise`:");
    for (l, c) in &base_by_level {
        println!("{}", row(l, c));
    }
    println!("\nway 3, a shelf life proposed (right: the same as the gold category's):");
    for (way, (proposed, right)) in &shelf {
        println!("{way:<34} proposed {proposed:>3}  right {right:>3}");
    }
    println!(
        "\nper label (= exact, ^ broader, X wrong, . missed, - rightly none), ways in this order: {}",
        columns.join(" | ")
    );
    for line in &detail {
        println!("{line}");
    }

    let now: Vec<(&str, Counts)> = base_by_level.into_iter().collect();
    assert_eq!(
        now.as_slice(),
        BASELINE,
        "recognise's counts moved: raise BASELINE with the change that moved them"
    );
}

#[cfg(test)]
mod scoring {
    use super::*;

    const FIXTURE: &str = "\
en:milks\t\tLaits|lait
en:semi-skimmed-milks\ten:milks\tLaits demi-écrémés
en:skimmed-milks\ten:milks\tLaits écrémés
en:potatoes\t\tPommes de terre
en:grenaille-potatoes\ten:potatoes\tPomme de terre Grenaille
";

    fn fixture() -> Taxonomy {
        Taxonomy::parse(FIXTURE)
    }

    fn tag(t: &Taxonomy, id: &str) -> TagId {
        t.tag(id).unwrap()
    }

    #[test]
    fn the_gold_set_reads_labels_sources_and_categories() {
        let t = fixture();
        let gold = parse_gold(
            &t,
            "# comment\n\
             LAIT 1/2 ECR\tticket-a\ten:semi-skimmed-milks|en:milks\n\
             \n\
             PAPIER TOILETTE\tticket-a\t-\n",
        )
        .unwrap();
        assert_eq!(
            gold,
            vec![
                GoldLabel {
                    label: "LAIT 1/2 ECR".into(),
                    source: "ticket-a".into(),
                    accepted: vec![tag(&t, "en:semi-skimmed-milks"), tag(&t, "en:milks")],
                },
                GoldLabel {
                    label: "PAPIER TOILETTE".into(),
                    source: "ticket-a".into(),
                    accepted: vec![],
                },
            ]
        );
    }

    #[test]
    fn a_gold_line_that_cannot_be_read_names_its_line() {
        let t = fixture();
        for (tsv, line) in [
            ("LAIT\tticket-a\n", 1),
            ("# c\nLAIT\tticket-a\ten:milks\textra\n", 2),
            ("LAIT\t\ten:milks\n", 1),
            ("\tticket-a\ten:milks\n", 1),
            ("LAIT\tticket-a\t\n", 1),
            ("LAIT\tticket-a\ten:unicorns\n", 1),
            ("LAIT\tticket-a\ten:milks|\n", 1),
            ("LAIT\tticket-a\ten:milks\nLAIT\tticket-b\t-\n", 2),
        ] {
            let err = parse_gold(&t, tsv).unwrap_err();
            assert!(err.starts_with(&format!("line {line}:")), "{tsv:?}: {err}");
        }
    }

    #[test]
    fn a_category_is_exact_broader_or_wrong() {
        let t = fixture();
        let semi = tag(&t, "en:semi-skimmed-milks");
        let milks = tag(&t, "en:milks");
        let skimmed = tag(&t, "en:skimmed-milks");
        let potatoes = tag(&t, "en:potatoes");
        assert_eq!(judge(&t, &[semi], Some(semi)), Verdict::Exact);
        assert_eq!(judge(&t, &[potatoes, semi], Some(semi)), Verdict::Exact);
        // An ancestor is right, broader.
        assert_eq!(judge(&t, &[semi], Some(milks)), Verdict::Broader);
        // A sibling, a descendant, an unrelated category are wrong.
        assert_eq!(judge(&t, &[semi], Some(skimmed)), Verdict::Wrong);
        assert_eq!(judge(&t, &[milks], Some(semi)), Verdict::Wrong);
        assert_eq!(judge(&t, &[semi], Some(potatoes)), Verdict::Wrong);
    }

    #[test]
    fn no_category_is_missed_or_rightly_none_and_any_category_for_none_is_wrong() {
        let t = fixture();
        let milks = tag(&t, "en:milks");
        assert_eq!(judge(&t, &[milks], None), Verdict::Missed);
        assert_eq!(judge(&t, &[], None), Verdict::RightlyNone);
        assert_eq!(judge(&t, &[], Some(milks)), Verdict::Wrong);
    }

    #[test]
    fn counts_add_up_and_attached_is_right_or_wrong() {
        let mut c = Counts::default();
        for v in [
            Verdict::Exact,
            Verdict::Exact,
            Verdict::Broader,
            Verdict::Wrong,
            Verdict::Missed,
            Verdict::RightlyNone,
        ] {
            c.add(v);
        }
        assert_eq!(
            c,
            Counts {
                exact: 2,
                broader: 1,
                wrong: 1,
                missed: 1,
                rightly_none: 1
            }
        );
        assert_eq!((c.labels(), c.attached()), (6, 4));
    }

    #[test]
    fn the_deepest_known_category_of_a_product_wins() {
        let t = fixture();
        // Open Food Facts lists ancestors too, in no order to rely on, and
        // categories the embedded taxonomy lacks (no French name).
        assert_eq!(
            deepest_known(
                &t,
                &[
                    "en:dairies",
                    "en:semi-skimmed-milks",
                    "en:milks",
                    "en:uht-milks"
                ]
            ),
            Some(tag(&t, "en:semi-skimmed-milks"))
        );
        assert_eq!(deepest_known(&t, &["en:milks"]), Some(tag(&t, "en:milks")));
        // A tie: the first listed.
        assert_eq!(
            deepest_known(&t, &["en:skimmed-milks", "en:semi-skimmed-milks"]),
            Some(tag(&t, "en:skimmed-milks"))
        );
        assert_eq!(deepest_known(&t, &["en:dairies"]), None);
        assert_eq!(deepest_known(&t, &[]), None);
    }

    #[test]
    fn one_edit_is_an_insertion_a_deletion_a_replacement_or_a_swap() {
        assert!(within_one_edit("saumon", "saumon"));
        assert!(within_one_edit("saunon", "saumon"));
        assert!(within_one_edit("saumo", "saumon"));
        assert!(within_one_edit("saumons", "saumon"));
        assert!(within_one_edit("sauomn", "saumon"));
        assert!(within_one_edit("crème", "crème"));
        assert!(within_one_edit("crme", "crème"));
        assert!(!within_one_edit("sanmun", "saumon"));
        assert!(!within_one_edit("sau", "saumon"));
        assert!(!within_one_edit("amusno", "saumon"));
    }

    #[test]
    fn candidates_resolve_to_one_tag_or_to_the_ancestor_of_all() {
        let t = fixture();
        let semi = tag(&t, "en:semi-skimmed-milks");
        let milks = tag(&t, "en:milks");
        let skimmed = tag(&t, "en:skimmed-milks");
        let potatoes = tag(&t, "en:potatoes");
        assert_eq!(resolve(&t, &[semi]), Some(semi));
        assert_eq!(resolve(&t, &[semi, semi]), Some(semi));
        assert_eq!(resolve(&t, &[semi, milks, skimmed]), Some(milks));
        assert_eq!(resolve(&t, &[semi, skimmed]), None);
        assert_eq!(resolve(&t, &[milks, potatoes]), None);
        assert_eq!(resolve(&t, &[]), None);
    }

    #[test]
    fn the_wider_match_takes_words_in_any_order_then_fuzzy_ones() {
        let t = fixture();
        let names = Names::new(&t, FIXTURE, "");
        let words = |s: &str| -> Vec<String> { s.split(' ').map(str::to_owned).collect() };
        // In any order, the name of the most words wins, a brand anywhere.
        assert_eq!(
            names.suggest(&t, &words("lactel lait ecreme"), false),
            Some(tag(&t, "en:skimmed-milks"))
        );
        assert_eq!(
            names.suggest(&t, &words("grenaille marque pomme terre"), false),
            Some(tag(&t, "en:grenaille-potatoes"))
        );
        // A word is used once.
        assert_eq!(names.suggest(&t, &words("pomme"), false), None);
        // `lai`, read as a truncation, stands for `lait` and for `laitier`,
        // never for both: one word of the label covers one word of a name.
        let tsv = format!("{FIXTURE}en:whey-drinks\t\tLait laitier\n");
        let wide = Taxonomy::parse(&tsv);
        let wide_names = Names::new(&wide, &tsv, "");
        assert_eq!(
            wide_names.suggest(&wide, &words("lai"), true),
            Some(tag(&wide, "en:milks"))
        );
        // A truncation, a typo: only when fuzzy.
        assert_eq!(
            names.suggest(&t, &words("lait demi ecr"), false),
            Some(tag(&t, "en:milks"))
        );
        assert_eq!(
            names.suggest(&t, &words("lait demi ecr"), true),
            Some(tag(&t, "en:semi-skimmed-milks"))
        );
        assert_eq!(
            names.suggest(&t, &words("pomme terre grenaile"), true),
            Some(tag(&t, "en:grenaille-potatoes"))
        );
        assert_eq!(names.suggest(&t, &words("papier toilette"), true), None);
    }

    #[test]
    fn a_truncation_takes_three_letters_and_a_typo_five() {
        let t = fixture();
        let names = Names::new(&t, FIXTURE, "");
        let set =
            |words: &[&str]| -> HashSet<String> { words.iter().map(|w| (*w).to_owned()).collect() };
        // A truncation of two letters stands for nothing; of three, for
        // every word of the names it begins.
        assert_eq!(names.candidates("ec", true), set(&[]));
        assert_eq!(names.candidates("ecr", true), set(&["ecreme"]));
        assert_eq!(names.candidates("pom", true), set(&["pomme"]));
        // One edit away: not at four letters, from five on.
        assert_eq!(names.candidates("lair", true), set(&[]));
        assert_eq!(names.candidates("pomne", true), set(&["pomme"]));
        assert_eq!(names.candidates("terrr", true), set(&["terre"]));
        // Never without `fuzzy`, nor for a word that holds a digit.
        assert_eq!(names.candidates("pomne", false), set(&[]));
        assert_eq!(names.candidates("pomm1", true), set(&[]));
        // A word of the names stands for itself only.
        assert_eq!(names.candidates("lait", true), set(&["lait"]));
    }
}

#[test]
fn a_label_has_no_empty_word() {
    // `l'ail`: the article `l`, a word of its own once the label is
    // normalized, normalizes to nothing when read alone.
    for in_sample in [false, true] {
        let words = label_words("Croûtons à l'ail pou", in_sample);
        assert!(words.iter().all(|w| !w.is_empty()), "{words:?}");
        assert!(words.contains(&"ail".to_owned()), "{words:?}");
    }
}
