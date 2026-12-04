//! Request/response shapes for the Agenda endpoints
//! (`apps/api/src/agenda/`), consumed by `apps/web`'s SSR client. Kept
//! field-for-field identical to `apps/api`'s wire structs so there is one
//! documented shape; only the fields `apps/web` needs are declared (serde
//! ignores extras like `created_at`/`updated_at` on deserialize). The
//! backend is *not* modified by this epic — these mirror it, they don't
//! replace it (contrast the Auth epic, where the structs physically moved).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `POST /groups/:id/events` request body.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct CreateEventRequest {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub all_day: bool,
    pub is_task: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rrule: Option<String>,
    /// Family members this event is for. `None`/empty defaults to
    /// `[creator]` on the backend (issue #73 — "assigned to the creator by
    /// default").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assignee_ids: Option<Vec<Uuid>>,
    /// Visible to its participants alone — its creator and `assignee_ids`
    /// (#620). `false` is a shared event, as every event was before.
    #[serde(default)]
    pub is_private: bool,
}

/// `PATCH /groups/:id/events/:event_id` request body. Every field is
/// optional; `completed` + `occurrence_at` drive per-occurrence completion
/// of a recurring task (see `apps/api/src/agenda/events.rs::update_event`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct UpdateEventRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub starts_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ends_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub all_day: Option<bool>,
    /// An empty string clears the recurrence (matches the backend's
    /// `Some("") => None` handling); `None` leaves it unchanged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rrule: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub occurrence_at: Option<DateTime<Utc>>,
    /// `None` leaves the current assignees untouched; `Some(_)` (even
    /// empty) replaces them, falling back to `[creator]` if that would
    /// leave none (see the backend's `resolve_assignees`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assignee_ids: Option<Vec<Uuid>>,
    /// `None` leaves the event's privacy unchanged (#620).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_private: Option<bool>,
    /// Which occurrences of a series the change applies to (#708). `None`
    /// is `All`, the whole series; the two others need `occurrence_at`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<EditScope>,
}

/// What a `PATCH` of a recurring event changes (#708).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum EditScope {
    /// The whole series: the row is updated in place.
    #[default]
    All,
    /// The occurrence at `occurrence_at` and every later one: the series is
    /// cut before it and a new series carries on from it.
    ThisAndFollowing,
    /// The occurrence at `occurrence_at` alone: the series excludes it and a
    /// one-off event takes its place.
    This,
}

/// `GET/POST/PATCH /groups/:id/events[/:event_id]` response body. For a
/// recurring task, `completed_at` on this base row is *not* authoritative —
/// per-occurrence completion is reported by `OccurrenceResponse` instead.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct EventResponse {
    pub id: Uuid,
    pub group_id: Uuid,
    pub created_by: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub location: Option<String>,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub all_day: bool,
    pub is_task: bool,
    pub completed_at: Option<DateTime<Utc>>,
    pub rrule: Option<String>,
    /// Family members this event is for. **Treat this list as possibly
    /// empty.** The `/agenda` write paths do keep at least one (the creator,
    /// by default — see `CreateEventRequest::assignee_ids` and the backend's
    /// `resolve_assignees`), but they are not the only way a row enters
    /// `events`, and the database carries no constraint of its own.
    ///
    /// The one known way this could still arrive empty holds only if one
    /// day several API instances run against the same database *on
    /// different binaries*: events predating `0011_event_assignees.sql`,
    /// which created the junction table empty, read through an instance
    /// built before `0013_backfill_event_assignees.sql` existed, at any time
    /// from the moment `0011` is applied until a newer instance's migration
    /// pass has applied `0013`. A second instance
    /// on the same binary cannot serve it: sqlx serialises migration passes
    /// behind an advisory lock, so it waits for the pass and then finds
    /// `0013` applied. A single instance cannot either:
    /// `apps/api/src/main.rs` finishes the migration pass before it binds its
    /// listener, and `infra/docker-compose.yml` runs one `api`. Were it to
    /// hold, the window would close when that pass finishes — those events
    /// then carry their creator.
    ///
    /// A second way stayed in that list after #105 had already closed it:
    /// the same events on a deployment where `0013` had run and inserted
    /// nothing. Read that file's header — migrations used to run on the
    /// runtime pool, whose role does not bypass `FORCE ROW LEVEL SECURITY`,
    /// so the statement's source selected zero rows, the INSERT said
    /// nothing, and the migration was recorded as applied; those rows did
    /// survive indefinitely. No database ever got there:
    /// `0013`'s header records that none had it recorded as applied when
    /// #105 landed, and migrations now run on `MIGRATION_DATABASE_URL` under
    /// a pass that refuses to start unless its connection provably bypasses
    /// RLS (`apps/api/src/migrations.rs`).
    ///
    /// A third one was listed here until #106: the Google Calendar import
    /// inserted into `events` and never into `event_assignees`, which held on
    /// every deployment, before or after any backfill, and did not go away on
    /// its own. It now assigns the account that ran the sync and rewrites the
    /// rows it wrote before (`apps/api/src/google_calendar/imports.rs`).
    ///
    /// So nothing left above outlives a finished migration pass. It is still
    /// a list of what is *known*, not a proof, and the database carries no
    /// constraint of its own — hence "possibly empty".
    ///
    /// Claiming an invariant here that no write path enforces was what let
    /// the dashboard render a bare "?" ring on those rows (#99). Readers must
    /// handle the empty case: `web/routes/home.rs::row_assignee_ids` falls
    /// back to the creator, `web/routes/agenda/detail.rs::assignees_html`
    /// drops its line.
    pub assignee_ids: Vec<Uuid>,
    /// Visible to its participants alone (#620): whoever reads it is one.
    #[serde(default)]
    pub is_private: bool,
}

/// The event an occurrence of the list belongs to: `EventResponse` without
/// its `description` (#1066). A series unrolls into up to 1 000 occurrences,
/// and each one used to carry the whole description again — 525 MB of JSON
/// for one daily event with a 512 KiB description. The description is read
/// on the event itself (`GET /groups/:id/events/:event_id`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct OccurrenceEvent {
    pub id: Uuid,
    pub group_id: Uuid,
    pub created_by: Uuid,
    pub title: String,
    pub location: Option<String>,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub all_day: bool,
    pub is_task: bool,
    pub completed_at: Option<DateTime<Utc>>,
    pub rrule: Option<String>,
    /// Possibly empty: see `EventResponse::assignee_ids`.
    pub assignee_ids: Vec<Uuid>,
    /// Visible to its participants alone (#620): whoever reads it is one.
    #[serde(default)]
    pub is_private: bool,
}

/// One expanded occurrence in a `GET /groups/:id/events?from&to` window.
/// The backend flattens `OccurrenceEvent` into this shape and, for a
/// recurring task, overrides `completed_at` with *that occurrence's*
/// completion (from `event_occurrence_completions`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct OccurrenceResponse {
    #[serde(flatten)]
    pub event: OccurrenceEvent,
    pub occurrence_starts_at: DateTime<Utc>,
    pub occurrence_ends_at: DateTime<Utc>,
}

/// `GET /groups/:id/events?from&to` response envelope.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct OccurrenceList {
    pub occurrences: Vec<OccurrenceResponse>,
}

/// `POST /groups/:id/events/:event_id/reminders` request body.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct CreateReminderRequest {
    pub offset_minutes: i32,
}

/// `POST /groups/:id/events/:event_id/reminders` (201) response.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ReminderResponse {
    pub id: Uuid,
    pub event_id: Uuid,
    pub offset_minutes: i32,
}

/// One element of `GET /groups/:id/events/:event_id/attachments`, and the
/// `POST …/attachments` (201) response.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct AttachmentResponse {
    pub id: Uuid,
    pub event_id: Uuid,
    pub filename: String,
    pub mime_type: String,
    pub size_bytes: i64,
    /// A thumbnail was stored with the file (#774): a picture only, never
    /// a video or a PDF. Absent from an older API's answer: `false`.
    #[serde(default)]
    pub has_thumbnail: bool,
}

/// One element of `GET /groups/:id/national-days?from&to` (#562), built from
/// `validation::national_days::NationalDay`. `kind` is `public_holiday`,
/// `clock_change` or `observance` (`NationalDayKind::as_str`), left a string
/// so a kind added later does not fail an older client's deserialization.
///
/// `school_holiday` (#563) is a period of the family's school zone: `date`
/// is its first day off and `end` its last, both included, either possibly
/// outside the range asked for. The other kinds are one day and carry no
/// `end`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct NationalDayResponse {
    pub date: NaiveDate,
    pub kind: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<NaiveDate>,
}

/// `GET /groups/:id/national-days?from&to` response envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct NationalDayList {
    pub days: Vec<NationalDayResponse>,
}
