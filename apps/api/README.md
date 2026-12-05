# apps/api — manage_our_home backend

Epic 1 — Auth + Groups. See `../../docs/architecture.md` and
`../../docs/idea.md` for product/architecture context.

## Setup

```
cp .env.example .env   # fill in real secrets
createdb manage_our_home
cargo sqlx prepare      # regenerate .sqlx query cache after schema changes
cargo run --bin migrate # applies migrations through MIGRATION_DATABASE_URL
cargo run               # checks the schema is current, refuses to start otherwise
```

The server does not migrate (#425): `migrate` applies the migrations and
exits, and the server only checks, on boot, that every migration it carries
is recorded as applied and unchanged — a pending, failed, edited or unknown
migration stops it with a non-zero exit and a message naming the versions.
Only `migrate` needs `MIGRATION_DATABASE_URL`. For local development,
`MIGRATE_ON_BOOT=true` makes `cargo run` apply them itself first, through
`MIGRATION_DATABASE_URL`, as before; any value other than `true`, `false` or
empty is refused.

`MIGRATION_DATABASE_URL` has no default and no fallback — `migrate` stops
before connecting if it is unset. For a single-role local database, point it
at the same superuser role `DATABASE_URL` uses; see "Deployment note on
Row-Level Security" below for why real deployments must not.

## Running tests

Tests need a reachable Postgres (used via `sqlx::test`, which provisions a
fresh throwaway database per test using `DATABASE_URL`'s server). The
connecting role must have `CREATEROLE` (RLS tests create/drop a scoped
throwaway role to prove isolation against a non-superuser connection —
see `tests/rls.rs`).

```
export DATABASE_URL=postgres://mhome:mhome@localhost:5432/postgres
cargo test
```

`DATABASE_URL`'s role is usually a superuser, which bypasses RLS, and by
default the handlers under test use it too. To drive them as the
`NOSUPERUSER NOBYPASSRLS` runtime role instead, as CI's `test` job does
(#213, #311), create that role with the default privileges the job
declares in `template1`, then set `FLOW_TEST_RUNTIME_ROLE` and
`FLOW_TEST_RUNTIME_ROLE_PASSWORD`. Only the handlers' pool switches role
(`runtime_pool` in `tests/common/mod.rs`): migrations, fixtures and
assertions stay on `DATABASE_URL`.

## Deployment note on Row-Level Security

RLS policies use `FORCE ROW LEVEL SECURITY`, but Postgres superusers (and,
without FORCE, table owners) always bypass RLS. The application's runtime
connection role must be a plain, non-superuser role that only owns the
privileges it needs — otherwise the RLS layer described in
`../../docs/architecture.md` is silently inert. Example role/grant for the
normal app connection (`DATABASE_URL`):

```sql
CREATE ROLE app_role LOGIN PASSWORD '...' NOSUPERUSER NOBYPASSRLS;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO app_role;
GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO app_role;
-- The account export's two cross-family functions (0019, #140) are not
-- executable by PUBLIC. When it runs, 0019 grants them to every role that
-- holds SELECT and INSERT on `events` granted to it by name, without
-- bypassing RLS (neither superuser, nor BYPASSRLS, nor a role named pg_*,
-- nor a member of pg_read_all_data / pg_write_all_data); a role created
-- after it, or holding those grants only through PUBLIC or another role,
-- needs this line.
GRANT EXECUTE ON FUNCTION account_export_group_ids(),
    account_export_received_invitations() TO app_role;
```

`app_role` no longer owns the tables (see `migration_role` below), so the
sequence grant is not optional: `audit_log.id` is `BIGSERIAL`, and an
`INSERT` by a non-owner without `USAGE` on its sequence fails on `nextval()`.

### `migration_role` (#105) — who applies the migrations

The role above is the one that serves requests. It is **not** the one that
applies the schema. Migrations run on their own connection,
`MIGRATION_DATABASE_URL`, as a third role that owns the tables and carries
`BYPASSRLS`:

```sql
CREATE ROLE migration_role LOGIN PASSWORD '...' NOSUPERUSER BYPASSRLS;
GRANT USAGE, CREATE ON SCHEMA public TO migration_role;
-- `0001_users_auth_groups.sql` opens on CREATE EXTENSION IF NOT EXISTS
-- pgcrypto. pgcrypto is a trusted extension, so a non-superuser may install
-- it — but only with CREATE on the *database*, which CREATE on the schema
-- does not confer. Without this line the very first migration stops on
-- "permission denied to create extension" and nothing is applied at all.
GRANT CREATE ON DATABASE manage_our_home TO migration_role;
-- Every table a migration creates belongs to migration_role, so the grants
-- the other two roles need must be declared as its default privileges —
-- otherwise the next migration ships a table nobody else can read.
ALTER DEFAULT PRIVILEGES FOR ROLE migration_role IN SCHEMA public
    GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO app_role, admin_role;
ALTER DEFAULT PRIVILEGES FOR ROLE migration_role IN SCHEMA public
    GRANT USAGE, SELECT ON SEQUENCES TO app_role, admin_role;
```

If you would rather not hand the migration role `CREATE` on the database,
install the extension once as a superuser instead — `CREATE EXTENSION IF NOT
EXISTS pgcrypto;` — and drop that `GRANT` line. `0001`'s statement is then a
no-op. That is the route `infra/postgres/init/01-roles.sh` takes, because a
superuser is running there anyway at first boot.

Why it exists: every family-scoped table is `FORCE ROW LEVEL SECURITY` with
a policy keyed on `current_setting('app.group_id', true)`, which is `NULL`
outside an HTTP request. DDL is not subject to RLS — which is why
`0001..0012`, all pure DDL, never noticed — but the moment a migration does
DML, `app_role` reads its source tables back **empty**. The statement
applies to zero rows, reports `INSERT 0 0`, exits 0, and `sqlx::migrate!`
records the migration as applied in the same transaction without ever
looking at the row count. It never runs again. Nothing logs, nothing warns.
`0013_backfill_event_assignees.sql` is the first migration to do DML and the
one that made this visible.

Two things it will not let you get wrong, mirroring `reconcile-attachments`
below:

- **`MIGRATION_DATABASE_URL` is required, with no `DATABASE_URL` fallback.**
  A fallback would put the migration back on the runtime role — precisely
  the configuration this section exists to rule out — and it would do so in
  silence. Unset, or set to an empty string, `migrate` refuses to run.
- **The connection is checked before anything is applied.** `migrations::apply`
  asserts `rolsuper OR rolbypassrls` for its own role and aborts if neither
  holds, so a `MIGRATION_DATABASE_URL` pointed at the wrong role fails loudly
  instead of recording a migration that did nothing. An unknown role fails
  closed too: the defect being guarded against leaves no trace, so an
  inconclusive answer is treated as a refusal.

The elevated connection is opened for the migration pass and closed again
before `migrate` exits (#425). The server holds no such credential: its boot
check reads `_sqlx_migrations` through `DATABASE_URL`, which the default
privileges above already grant `SELECT` on.

`infra/` sets this up for the shipped compose stack:
`postgres/init/01-roles.sh` creates `app_role`, `migration_role` and
`admin_role` at first boot of the postgres volume, and `docker-compose.yml`
passes `MIGRATION_DATABASE_URL` to the one-shot `migrate` service only, and
`DATABASE_URL` (as `app_role`, since #311) to the api service, which starts
once `migrate` has exited 0.

### The account export's functions (#140, #620) — narrow questions across families

`GET /account/export` must reach what the caller wrote in a group they have
left (leaving deletes the membership, not the content), and the invitations
other members addressed to their email. `app_role` can see neither: every
family-scoped policy needs `app.group_id` first. `0019_account_export_groups.sql`
answers these two questions with `SECURITY DEFINER` functions owned by
`migration_role`, whose `BYPASSRLS` is what lets them look, both with a
pinned `search_path` and both answering for the user of `app.user_id` only:

- `account_export_group_ids()` returns group ids only. The content itself is
  then read group by group through `scoped_tx`, under the ordinary policies.
- `account_export_received_invitations()` returns the invitations addressed
  to the account's email — group id and name, sender's display name, dates —
  without their token, and nothing else of the group.

Two more, from `0045_export_own_rows_on_private_events.sql` (#620), answer a
different question: a private event is visible to its participants alone, so a
person taken off its "pour qui" no longer sees it — nor, through the policies
that join back to `events`, the attachment or occurrence completion they left
on it. The export would drop rows that still name them. The content of those
two tables is therefore not read through the ordinary policies:

- `account_export_event_attachments(group_id)` and
  `account_export_event_completions(group_id)` return the caller's own rows
  (`uploaded_by` / `completed_by` = `app.user_id`) in the group of
  `app.group_id`, and nothing of the event. Unlike the two above they stay
  executable by `PUBLIC`: they answer only for the caller, in the caller's
  group, so there is nothing across families to withhold.

The first two are not executable by `PUBLIC`: see the `GRANT EXECUTE` line in the
`app_role` snippet above. The first two rely on the owner bypassing RLS — a
`migration_role` without `BYPASSRLS` (which `migrations::apply` refuses
anyway) would make them answer nothing, and the export would silently fall
back to current groups and drop received invitations (and, for the last two, the attachments and completions the caller left on private events).

### Epic #8 — `admin_role` (superadmin endpoints)

The eleven `/admin/*` endpoints (seven in `src/user_admin/`, the four of the
shared library's moderation in `src/recipes/library_moderation.rs`, #908)
are a deliberate, narrow exception to the RLS boundary above: a superadmin
needs to list groups and users across every family, which the normal RLS-scoped role can never do
by design. Rather than weaken the `groups`/`group_members` policies, that
one code path runs on a **second** connection pool (`AppState.admin_db`,
`ADMIN_DATABASE_URL` env var), authenticated as a dedicated role with
`BYPASSRLS`. Application code still gates access before any query ever
reaches this pool — see the `SuperAdminUser` extractor, which requires a
valid session *and* `users.is_superadmin = true`, else 403 — so `BYPASSRLS`
here is a controlled, audited exception rather than a general bypass.

Seven other things run on this pool, and none is a request handler:

- the **daily attachment reconcile** pass (#215, see the Ops section below),
  which needs the unscoped `event_attachments` read and deletes nothing in
  Postgres — only MinIO objects;
- the **hourly retention purge** (#138, `src/jobs/retention_purge.rs`),
  which `DELETE`s rows, across every family, from `audit_log`,
  `email_verification_tokens`, `users` (the unverified accounts, #834),
  `password_reset_tokens`, `invitations`, `notifications` (#534),
  `sessions`, the limiters' counters (`login_throttle`, #427;
  `rate_limit_log` and `csp_report_throttle`, #428) and the closed
  `library_reports` (#908), after closing as `lapsed` (an `UPDATE`) the
  open reports whose publication is gone. It, the account purge below,
  four superadmin handlers and the
  reminder worker are the only code on this pool that deletes Postgres
  rows — not the only code that writes them:
  ten of the eleven `/admin/*` handlers, all but `GET /admin/library/reports`,
  `INSERT` into `audit_log`, `deactivate_user` also `UPDATE`s `users`
  and `sessions`, `reactivate_user` `users` and `sessions`, deletes
  the account's pending `account_reactivation_requests` row (#256, #289)
  and, for each group the account comes back to without an owner,
  `UPDATE`s `group_members` to name an heir (#323),
  `refuse_reactivation` deletes that row and `UPDATE`s `users`
  (#289), `designate_owner` `UPDATE`s `group_members` (#323),
  `dismiss_report` `UPDATE`s the `library_reports` row,
  `withdraw_publication` deletes the `library_recipes` row (its
  ingredients and publisher row with it), `INSERT`s or `UPDATE`s its
  source's `library_withdrawn_sources` row and `UPDATE`s its open
  `library_reports`, and `lift_withdrawal` deletes that
  `library_withdrawn_sources` row (#908); the reminder worker below `UPDATE`s `scheduled_notifications` and `INSERT`s
  into it (#293), `INSERT`s into `notifications` (#534), and after each
  push `DELETE`s or `UPDATE`s the device's `push_subscriptions` row
  (#306); the expiry pass below `INSERT`s into `notifications` (#534).
  Of the eleven tables this first step purges, only `invitations`, `notifications` and
  `library_reports` are RLS'd at all, all three `FORCE ROW LEVEL SECURITY`:
  with no `app.group_id` nor `app.user_id` set, their `DELETE` on the
  runtime role matches **no row** and the pass would
  report a clean sweep having erased none of the invited third parties'
  addresses it exists to erase, nor any notification or closed report. So it calls the same `ensure_bypasses_rls`
  guard as the reconcile pass — `rolsuper OR rolbypassrls` on its own
  connection — and aborts the whole pass otherwise, the eight other
  tables included, logging `retention purge job failed` at ERROR once an
  hour and deleting nothing. The same pass then runs two more steps, each
  in its own transaction behind its own `ensure_bypasses_rls`: the till
  `receipts` past their use (#1042), and the anonymisation of the
  unverified accounts past their week that authored content shared with
  a family (#1068) — `account_purge::anonymise`, the account purge's own
  operation below: it `UPDATE`s the `users` row and deletes the account's
  personal rows in some twenty tables, `FORCE ROW LEVEL SECURITY` ones
  among them (`group_members`, `message_read_state`, `event_assignees`,
  `invitations`, `calendar_imports`, `receipts`). Both refuse a role
  without `BYPASSRLS` as the first step does;
- the **hourly account purge** (#139, `src/jobs/account_purge.rs`), which,
  for each account past its 30-day grace period, or deactivated by the
  superadmin for 2 years with no first reactivation request pending
  (#256, #289), deletes its personal rows
  (`group_members`, `message_read_state`, `event_assignees`, `sessions`,
  `account_reactivation_requests`, `push_subscriptions` (#306),
  `notifications` — those it received and those it caused, whose text
  may carry its display name (#534) —, `stock_expiry_announcements`
  (#700), its food constraints (`user_allergies`, `allergy_sharing`,
  `user_dislikes`, #817), the recipes it published to the shared library
  (`library_recipes`, with their ingredients and publisher rows, #905;
  the copies families made of them stay), the `library_reports` it made
  (#908),
  tokens, OAuth identities, its own `audit_log` entries, the `invitations`
  and `calendar_imports` it created) and anonymises its `users` row. Each
  group it owned passes to an heir when a member is eligible (`UPDATE` of
  `group_members`, #323), and a group left with no member at all is
  deleted with its content;
  each pass also emails the members named heirs and stamps their
  `group_members` row once the email has gone. Thirteen of
  the tables it deletes from, `groups` among them, are
  `FORCE ROW LEVEL SECURITY`; the pass calls the same
  `ensure_bypasses_rls` guard and, on a role that does not bypass RLS,
  logs `account purge job failed` at ERROR once an hour and purges no one.
  Before purging, each pass emails the holders of accounts deactivated for
  2 years less 30 days (`deactivation_notice_sent_at`); that half reads
  and stamps `users` only, which is not RLS'd, and runs on any role;
- the **event reminder worker** (#293, `src/jobs/scheduled_notifications.rs`),
  which every minute reads the due `scheduled_notifications` of every
  family, emails each event's creator, pushes to their devices, or both,
  per their reminder channel —
  forgetting a device its push service no longer knows, or one failing
  for too long, and recording the answer of the others in
  `push_subscriptions` —, `INSERT`s the creator's entry into
  `notifications` whatever the channel (#534, once per due row), and
  `UPDATE`s each row's status
  (`sent`, `failed`, or its attempt count); and every hour reads the
  reminders of every recurring event from `event_reminders` and `events`
  and `INSERT`s the occurrences newly in range into
  `scheduled_notifications`. Both `scheduled_notifications` and `events`
  are `FORCE ROW LEVEL SECURITY` and the worker sets no `app.group_id`:
  on the runtime role it would find no reminder due and send none. Each
  pass checks `rolsuper OR rolbypassrls` on its connection and, otherwise,
  logs `scheduled_notifications send failed` (every minute) or
  `scheduled_notifications refill failed` (every hour) at ERROR and does
  nothing;
- the **hourly expiry pass** (#534, `src/jobs/stock_expiry.rs`), which
  reads the `stock_items` of every family whose expiry date falls within
  the « bientôt » window (today to 3 days ahead) and `INSERT`s a
  `notifications` row for every active member of the item's family, once
  per item and date. `stock_items` is `FORCE ROW LEVEL SECURITY`: the
  pass calls the same `ensure_bypasses_rls` guard and, on a role that
  does not bypass RLS, logs `stock expiry pass failed` at ERROR once an
  hour and writes nothing;
- the **daily expiry recap** (#566, `src/jobs/stock_expiry_recap.rs`),
  which every 5 minutes takes the active `users` who keep the recap on
  (`expiry_digest_enabled`, #853), whose recap hour
  (`expiry_digest_hour`, Europe/Paris, #700) has come and who had no pass
  yet that day (`expiry_digest_sent_on`), reads the `stock_items` of their
  families of quantity > 0 whose expiry date is at most 3 days ahead,
  expired ones included, and not yet announced to them for that date,
  `INSERT`s one `notifications` row per member and family that has some,
  and records what it announced (`stock_expiry_announcements`) and the
  day of the pass in the same transaction; then pushes the devices of
  those members whose channel includes notifications. Same
  `ensure_bypasses_rls` guard: on a role that does not bypass RLS it logs
  `stock expiry recap failed` at ERROR and writes nothing;
- the **daily thumbnail catch-up** (#777, `src/jobs/thumbnail_catch_up.rs`),
  which reads, 20 rows at a time, the `event_attachments` of every family
  that are JPEG, PNG or WebP pictures without a `thumbnail_key`, makes
  each one's thumbnail as an upload would (#774), stores it in MinIO and
  `UPDATE`s `thumbnail_key`; a picture that does not decode, or whose file or
  thumbnail failed in storage on three passes, is counted in `thumbnail_attempts`
  and left alone. Same `ensure_bypasses_rls` guard: on a role that does
  not bypass RLS it logs `thumbnail catch-up job failed` at ERROR and
  writes nothing.

Every api process starts these jobs, and each pass runs in one process at a
time (#426, `src/jobs/single_runner.rs`): before a pass, the process opens
a connection of its own and asks Postgres for that job's advisory lock
(`pg_try_advisory_lock`, one key per job, and the reminder worker's sending
and refilling passes each have their own). A process that does not get it
skips that tick; the lock is released when the pass closes its connection,
or with the session if that connection is lost, and another process takes
it on its next tick. A connection cut silently (a network partition, a
node lost) is noticed by the server through TCP alone, which the lock's
session bounds to a minute: it sets `tcp_keepalives_idle=30`,
`tcp_keepalives_interval=10`, `tcp_keepalives_count=3` and
`tcp_user_timeout=60000` itself, so the server's defaults (the OS's, two
hours) do not apply. Each pass holds one connection to the database on top
of the pool's while it runs.

No request handler other than the eleven `/admin/*` ones touches `admin_db`.

```sql
CREATE ROLE admin_role LOGIN PASSWORD '...' NOSUPERUSER BYPASSRLS;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO admin_role;
```

If `ADMIN_DATABASE_URL` isn't set, `main.rs` falls back to `DATABASE_URL`
(convenient for local dev where a single role is fine); production
deployments should always set both to the distinct roles above.

## Ops: `reconcile-attachments` (#58)

Second binary in this crate. Finds objects in the MinIO attachments bucket
that no `event_attachments` row points at, nor any `users.avatar_key` (the
profile photos, under `avatars/`, #467), nor any `receipts.storage_key`
(the receipts, #1036), and — only with `--apply` — deletes them.

```
cargo run --bin reconcile-attachments -- --help
cargo run --bin reconcile-attachments               # dry run, 24h window
cargo run --bin reconcile-attachments -- --apply
```

Orphans come from three places. Two are historic and now closed: events
deleted before #56, and groups deleted before #59. The third is ongoing —
`upload_attachment` writes the object before the metadata row commits
(`src/agenda/attachments.rs`). #63 reordered that handler so a failed
`put_object` rolls the row back, which removed the old compensating
delete, but two gaps survive it: a failed `tx.commit()` leaves the object
with no row, and a client disconnect or process death drops the future so
the transaction rolls back while the object stays. Orphans therefore keep
accruing at a low rate.

**The API runs this pass itself, daily, with deletion on** (#215,
`src/jobs/attachment_reconcile.rs`): first pass at startup, then every 24h,
default 24h window, whole bucket. An orphan has no row, so neither account
nor group deletion ever reaches it; without the schedule a user's file
would stay in the bucket until someone ran the binary. The job runs on the
admin pool (`ADMIN_DATABASE_URL`): if that pool falls back to a
`DATABASE_URL` role without `BYPASSRLS`, the guard below refuses every pass
and the job logs `attachment reconcile job failed` at ERROR once a day,
deleting nothing. Each pass logs its counts at INFO, and each key at INFO
before deleting it. The binary stays for dry runs and `--prefix`-scoped
passes.

Two things it will not let you get wrong:

- **The binary requires `ADMIN_DATABASE_URL`, with no `DATABASE_URL`
  fallback.** (The scheduled job inherits `main.rs`'s fallback for the admin
  pool, described above; the RLS check below is what stops it there.)
  `event_attachments` is `FORCE ROW LEVEL SECURITY`, so an unscoped
  `SELECT storage_key` on a normal app connection returns **zero rows, not
  all rows** — and zero known keys means every object in the bucket
  classifies as an orphan. The pass checks `rolsuper OR rolbypassrls` for
  its own connection and aborts if neither holds, so a misconfigured run
  fails loudly instead of emptying the bucket. Point it at `admin_role`.
- **Objects newer than `--min-age-hours` (default 24) are never deleted.**
  `put_object` runs well before the row commits, so a freshly written
  object with no row may be a live upload mid-flight rather than garbage.

  Corollary: **`--min-age-hours 0` disables that protection entirely.** It
  makes every unreferenced object eligible the instant it is listed,
  including the ones belonging to uploads in flight right now — their row
  has not committed yet, so they are indistinguishable from garbage and
  the pass will delete the bytes out from under a request the user is
  watching succeed. It exists for tests, which pin the clock instead of
  sleeping out a real window. Don't use it against a live stack; if you
  need a narrower window there, give it a real one (`--min-age-hours 1`).

`--prefix` narrows the listing; keys are `{group_id}/{event_id}/{uuid}`, so
`--prefix <group-id>/` walks one family. Every deleted key is written to
stdout and logged at INFO before the delete — the delete is unrecoverable
and that record is the only trace left.

## Ops: where a login's time goes (`login_timing`, #113)

`POST /auth/login` splits its own wall time between the argon2 verification,
its two SQL statements and the remainder, and emits the split as one
structured line. The line is a `debug` event on its own tracing target, so
an **already-built** binary reports it — no rebuild, no patch:

```
RUST_LOG=login_timing=debug ./manage_our_home
```

```
DEBUG login_timing: login timing outcome="ok" total_us=271310 lookup_us=435
  verify_us=257946 session_us=13498 sql_us=13917 other_us=27
```

(A line from before #427, which added `throttle_us`.)

- `throttle_us` — the login lock's transactions (#427): its admission,
  before everything else, and on a success the one that clears the pair,
  each with its pool checkout
- `lookup_us` — `SELECT … FROM users WHERE email = $1`, plus the pool
  checkout it waits for first
- `verify_us` — argon2id verification (CPU, no I/O)
- `session_us` — `INSERT INTO sessions … RETURNING id`, its commit, and its
  own pool checkout
- `sql_us` — `throttle + lookup + session`
- `other_us` — `total` minus the four above: cookie building, the handler's
  own bookkeeping. It is the thinnest of the five, tens of microseconds, and
  nothing that blocks lives in it.

Two costs are **not** in `other_us`, and both surprise people:

- **Waiting for a database connection** is inside `throttle_us`, `lookup_us` or
  `session_us`, whichever asked for it — the handler goes through the pool,
  not a held connection. Kill the pool's connections
  (`pg_terminate_backend`) and those two jump by orders of magnitude while
  `other_us` does not move: 0,70 ms → 35,9 ms on `lookup_us`, 6,2 ms →
  39,2 ms on `session_us`, `other_us` 37 µs → 30 µs.
  A corollary for reading the numbers: `lookup_us` is checkout **plus**
  query, and the `SELECT` is the small half — an index scan on
  `users_email_key` whose `Execution Time` is a few hundredths of a
  millisecond, two orders of magnitude under a `lookup_us` of ~0,4 ms.
  The figures in this bullet are the ones reported in the body of #177,
  measured in that PR's own environment; they are not constants of the
  instrument, and another machine, another build profile or a loaded CI
  runner gives other values. What carries over is
  which phases move and which one does not, not by how much.
- **Request-body deserialization** is outside `total_us` entirely: axum's
  extractor runs it before the handler starts.

One line per request **that reaches the handler**, and `outcome` says which
of four endings produced these phases. Requests axum's extractor refuses
never reach it and emit nothing: malformed JSON (400), a missing `password`
(422), a wrong or absent `content-type` (415). A `/auth/login` request with
no line is one of those, not a lost measurement.

- `"ok"` — the login completed.
- `"rejected"` — 401: unknown email, Google-only account, wrong password, or
  unverified address. Since #178 every one of them pays `lookup_us` **and**
  `verify_us` — an account with no stored hash is checked against a decoy —
  so only `session_us` is zero. A `"rejected"` line with `verify_us=0` is
  the enumeration oracle back.
- `"throttled"` — 429: the (client address, email) pair is locked (see
  below). Every phase but `throttle_us` is zero: the lock is consulted before the lookup
  and before argon2id, which is the point of it.
- `"error"` — every error that is not one of the above. On today's login path those
  are 500s (a statement failed, or the hashing did), but read the label as
  "not a refusal" rather than as a status code: it is derived from the error
  type, so anything new on this path lands here instead of being mislabelled
  a refusal. Phases are zero here too, for the opposite reason — not "never
  needed" but "never finished". The two are kept apart on purpose: collapsed
  into one label, a crashed `INSERT` would read as a wrong password and the
  phase that actually broke would be invisible.

Numbers measured on this instrumentation are in the body of the PR that
added it. The short version: on the debug profile the e2e gate builds,
`verify_us` is ~95 % of the request and none of the three phases grows with
the size of `users` — so a login that gets slower as a database fills up is
not getting slower here.

**Which refusal was it?** Deliberately not on that line (#178). Whether a
401 came from an unknown email, a Google-only account, a wrong password or
an unverified address is exactly what the enumeration oracle leaked; a log
line saying so per request would hand it to whoever reads the journal. The
split is published instead as a cumulative aggregate on the same target, at
most once a minute and only once at least 20 new **refusals** have happened
since the previous line, with seven counts and nothing that identifies an
attempt:

```
DEBUG login_timing: login branches ok=41 unknown_email=3 no_password=0
  wrong_password=5 unverified=1 throttled=0 error=0
```

The counts are since the process started. To check the fix still holds, the
refusal counters should move while the per-request `verify_us` of
`"rejected"` lines stays in one population.

The batch is counted in refusals, not logins, because the per-request line
already says `ok`, `throttled` or `error`: with a batch of logins, 19 `ok`
and one `rejected` between two lines would let the difference name that
refusal's branch. What it guarantees is that at least 20 `"rejected"` lines
separate two aggregate lines and that their branches are only given in
total. That is not anonymity: if all 20 took the same branch the difference
says so for each, and someone who reads the journal *and* sends 19 of the
refusals with emails they know to be unknown can isolate the 20th.

## Registration, forgotten password, verification resend: the response floor (#571)

`POST /auth/register`, `POST /auth/password/forgot` and
`POST /auth/verify-email/resend` give the same answer whatever account
holds the address, but one branch mails from within the request and
another mails nothing: without a floor, the stopwatch told the two apart.
Each now holds its answer until **`AUTH_RESPONSE_FLOOR_MS`** milliseconds
have passed since it started, whatever it did (`auth::response_floor`):

- **2000 when unset**, the smallest accepted too; blank means the default,
  anything else but a whole number from 2000 refuses to start. Per replica.
- `register`'s 422s (fields the form can point at) depend on no account and
  are not held back; neither are the 400/415/422 axum's extractor answers
  before a handler runs.
- The floor only holds if the slowest branch fits under it, so what that
  branch waits on is bounded: the email gets **1.5 s in all**
  (`SMTP_TIMEOUT` — lettre's own timeout, set to the same value in
  `main.rs`, bounds the connection only), the "account exists" notice cap
  **250 ms** to admit a notice (`NOTICE_ADMISSION_TIMEOUT`, see below), and
  the argon2id hash and the statements are allowed 250 ms
  (`WORK_ALLOWANCE`). Their sum is the 2000 ms minimum. An email given up
  at its deadline is logged and the answer is the usual one; a notice not
  admitted in time is not sent.
- The arbitration (2026-10-22) set the floor at twice the longest expected
  branch at least: `register` on a new address, measured without a relay,
  its full send estimated; the figures are in the body of the PR that
  added the floor.

What it does not cover: a branch slower than the floor for another reason
— the handlers' own pool exhausted, Postgres stalled — answers late, and
by then every branch of the route is late with it. The background jobs'
emails share the transport and its 1.5 s connection timeout, not the
deadline on the whole send.

## Login lock and client addresses (#178)

`POST /auth/login` admits at most 10 attempts per **(client address, email)**
pair within 15 minutes, then locks the pair for 15 minutes and answers `429
{"error": "too_many_attempts"}`. The pair, never the email alone: a lock per
account would let anyone who knows a household member's address lock them
out. Constants are in `src/auth/throttle.rs`.

An attempt is **counted when it is admitted**, in the same step as the lock
check and before any work; a success then clears the pair. So a locked
request costs no argon2id, and a burst of concurrent requests on one pair
gets 10 hashes, not one per request (counting refusals only once known let
40 concurrent attempts through as 40 × 401). An attempt that ends in a 500
counts too.

One address holds at most **50 pairs** — distinct emails tried from it that
have neither succeeded nor gone stale (50 per household address is a user
decision on #178). A 51st email from that address gets
the same 429, and only that address pays for it. Without that share, one
address could fill the table and churn new emails to evict, and so reset,
the pair it was attacking (measured against the previous version: 9 000
attempts admitted on one pair for 1 000 new emails).

The table holds at most 10 000 pairs, so a full table spans at least 200
addresses — 200 distinct /64 blocks, for IPv6 clients. When it is full of
live pairs, a new pair **evicts** one from the
addresses holding the most pairs — among all their pairs taken together, the
unlocked one with the oldest window; a locked one, soonest to expire, only
if none of those addresses holds an unlocked pair — rather than going
uncounted. A pair can only be evicted once no address holds more pairs than
its own: for an address holding `k` pairs that takes the table spread over
at least `10 000 / k` addresses (10 000 for an address holding one).

Each eviction resets up to 10 attempts on the evicted pair, its lock
included — a locked pair can be evicted, and then admits ten fresh attempts —
and **it can be repeated**: an attacker who controls enough addresses to keep the table full
replays it as often as they like within one window, and nothing bounds the
total. The review of #178 measured 27 000 attempts admitted on one pair for
3 000 cycles in one window (figure from the review, not reproduced here).
The share makes every cycle cost a full table of live pairs spread over at
least 200 addresses; it does not limit the number of cycles.

The counters are **in Postgres** (#427), in the `UNLOGGED` table
`login_throttle` (migration `0028`): every replica counts against the same
rows, and a restart of the API keeps them (a crash of Postgres truncates
an `UNLOGGED` table, which lifts every lock early). **Neither the address
nor the email is stored**: a row holds an HMAC-SHA256 of the client address
and one of the (address, email) pair, keyed from `LOGIN_THROTTLE_KEY`. The
share is counted on the address's pseudonym. Every replica must be given
the same key, or each counts on its own; changing it only resets the
counters. The variable is required: unset, or shorter than 16 bytes once
trimmed, the API refuses to start (`infra/generate-env.sh` draws one).

Each attempt is one transaction, serialised per client address by an
advisory lock, on the database's clock. An admitted attempt writes its
pair's row. A new email from an address also deletes that address's
stale pairs; once within its share it takes a table-wide lock, deletes
the rows whose window started more than 30 minutes ago (`WINDOW +
LOCKOUT`, past which no pair can still be locked), from every address,
and on a full table evicts one pair. An attempt on a pair already locked
changes nothing. The hourly retention purge (`jobs::retention_purge`)
deletes the same 30-minute-old rows, so they go even when no new pair
comes. The runtime role needs `SELECT, INSERT, UPDATE, DELETE` on the
table — the `app_role` grant of the Row-Level Security note covers it
when run after the migration.

An attempt holds a connection while it waits on its address's lock, so
the throttle has a pool of its own (#454): **`LOGIN_THROTTLE_POOL_SIZE`**
connections per replica (#482), 4 when unset or blank
(`throttle::POOL_SIZE`), on `DATABASE_URL` and as its role, opened on
first use. Anything but a whole number from 1 — `0`, `four` — refuses to
start rather than fall back to 4. A burst of attempts from one address
queues there and slows other logins, not the rest of the API; attempts
from one address are decided one after the other whatever the size, which
only lets distinct addresses proceed together.

**The other rate limits count the same way (#428).** The recipe import
(`recipes::import::RATE_LIMIT` per member per 10 minutes), the reads sent
to Open Food Facts (`stocks::openfoodfacts::RATE_LIMIT` a minute, for the
whole server), the "account exists" notice `POST /auth/register` mails to
a verified address (`auth::account_exists_notice::RATE`, 3 per address per
24 hours, #570), the native Google sign-in's `POST /auth/google/nonce` and
`POST /auth/google/id-token` together (`auth::google_id_token::RATE`, 20
per client address per 10 minutes, #669) and `POST /csp-report`
(`csp_report_throttle::MAX_REPORTS` per client address per 15 minutes) are
counted in the `UNLOGGED` tables `rate_limit_log` and `csp_report_throttle`
(migrations `0029`, `0043` and `0050`),
under an advisory lock per counted subject and on the database's clock, so
N replicas allow what one does. Their rows hold HMAC pseudonyms keyed from
the same `LOGIN_THROTTLE_KEY`, each limit under a label of its own. The
hourly retention purge deletes a `rate_limit_log` row on its first pass
once the row's newest admission is its own limit's window old
(`rate_limit::LIMITS`), and a `csp_report_throttle` row on its first pass
once its window is over. A database error refuses the request: a 500 for
the import and the CSP report, a scan without a product for Open Food
Facts, no notice — with the registration's usual answer — for the
account-exists email, and a 500 for the Google sign-in.

Their admissions hold a connection while they wait on their subject's
lock too, so they have pools of their own as well (#483), on
`DATABASE_URL` and as its role, opened on first use, and validated like
the login lock's (blank means the default, anything but a whole number
from 1 refuses to start):

- **`CSP_REPORT_POOL_SIZE`** connections, 2 when unset
  (`csp_report_throttle::POOL_SIZE`), for `POST /csp-report` alone. The
  route answers anyone without a session: a flood of reports queues there
  and delays other reports, not the rest of the API nor the other limits.
- **`RATE_LIMIT_POOL_SIZE`** connections, 2 when unset
  (`rate_limit::POOL_SIZE`), shared by the recipe import and Open Food
  Facts, both behind a session. Open Food Facts counts one subject, the
  whole server, so its admissions are decided one after the other anyway.
- **`ACCOUNT_EXISTS_NOTICE_POOL_SIZE`** connections, 1 when unset
  (`auth::account_exists_notice::POOL_SIZE`), for the "account exists"
  notice cap of `POST /auth/register` alone (#570). The route answers
  anyone without a session: a burst of registrations queues there, not in
  the handlers' pool nor in the one the import and Open Food Facts share.
  With one connection, a burst on one address delays the notices of the
  other verified addresses too: an admission waits 250 ms at most, then
  sends nothing, so the queue stays under the response floor (#571).
- **`GOOGLE_SIGN_IN_POOL_SIZE`** connections, 1 when unset
  (`auth::google_id_token::POOL_SIZE`), for the native Google sign-in's
  two routes alone (#669), which answer anyone without a session.

**Connection budget, per replica.** Count, against Postgres's
`max_connections`: the handlers' 20, the admin pool's 5, the login lock's
`LOGIN_THROTTLE_POOL_SIZE` (4), `CSP_REPORT_POOL_SIZE` (2),
`RATE_LIMIT_POOL_SIZE` (2), `ACCOUNT_EXISTS_NOTICE_POOL_SIZE` (1),
`GOOGLE_SIGN_IN_POOL_SIZE` (1) and one per background job pass running
(#426) — 35 plus the job passes with the defaults, once per replica.

**What counts as one address (#198).** An IPv4 address stands for itself. An
IPv6 one is reduced to its **/64** before it is used as a key: a residential
line is delegated a whole /64 and picks any address inside it, so the /128 on
the wire is a handle the client renews at will — keyed on it, neither the
lock nor the 50-pair share bounds anything. The grouping stops at /64, the
smallest block an end site is delegated; /56 and /48 go to different
subscribers, and grouping there would hand out the lockout as a weapon.
`::ffff:a.b.c.d` is folded back to `a.b.c.d` first (unreachable with the
`0.0.0.0` listener shipped here, but a `::` listener would deliver it, and
masking those to /64 would fold all of IPv4 into a single key).

This bounds the rotation, it does not end it: a subscriber delegated a /56
holds 256 /64s and a /48 holds 65 536, each a key of its own — at least
2 560 and 655 360 attempts per window on one email. Those are floors, not
ceilings: eviction from a full table resets pairs and nothing bounds how
often it is replayed (see above). Grouping wider is not the answer (those
blocks belong to different subscribers); a cap on the number of blocks
would have to sit above the key, and none exists today.

The /64 never groups two subscribers of the global unicast space together.
That is not an absolute over the whole address space: `64:ff9b::/96`
(NAT64) and the deprecated `::a.b.c.d` carry an IPv4 address in their low
bits, so every client behind such a translator would collapse onto one key.
Neither form reaches the `0.0.0.0` listener shipped here and neither is
canonicalised; a translator in front of a `::` listener would need the same
treatment as `::ffff:`.

The client address comes from `X-Forwarded-For`, which is only believed from
a peer listed in **`TRUSTED_PROXY_CIDRS`** (comma-separated CIDRs or bare
addresses; default `127.0.0.0/8,::1/128,172.16.0.0/12`). The entry used is
the rightmost one that is not itself a trusted peer. From any other peer the
header is ignored and the peer address is the client. The API refuses to
start on a malformed list.

Get this list wrong and the lock fails in one of two ways:

- **too narrow** (it misses `caddy`/`web`): every browser resolves to the
  proxy's address, and the lock becomes one lock for the whole household;
- **too wide** (it covers addresses browsers connect from): **if those
  clients can reach `web` or `api` directly** — not only through Caddy,
  which discards the header a browser sends — they choose their own
  address, dodge the lock, or aim it at someone else. With
  `infra/docker-compose.yml` as shipped only Caddy publishes a port, so this
  needs a port published on `web` or `api`, or a client on the Compose
  network itself.

apps/web relays the chain on its internal call and appends the address it
saw (`apps/web/src/client_ip.rs`). Caddy replaces any `X-Forwarded-For` a
browser sends with the address it saw (checked against `caddy:2`, see
`infra/Caddyfile`).

### When Caddy cannot see the browser's address

Everything above assumes the address Caddy accepts the connection from *is*
the browser's. With Compose's `ports: "80:80"` that holds only when Docker
forwards the port with NAT rules that keep the source address. It does
**not** hold when the connection goes through `docker-proxy`, Docker's
userland proxy, which reconnects to the container from the network's
gateway: every browser then reaches Caddy as the same `172.x.0.1`. That is
the case, among others, for

- an IPv6 client on a host whose Compose network is IPv4-only;
- Docker Desktop (macOS, Windows), where the port goes through its VM proxy;
- rootless Docker, whose port driver hides the source by default;
- a daemon started with `"userland-proxy": true` where the NAT rules do not
  apply (loopback traffic, for instance).

There is no error: the gateway sits inside `172.16.0.0/12`, so every hop is
trusted and every client resolves to the gateway. `client_ip::resolve` does
know when it falls back to a trusted address — no untrusted hop in the
chain — but nothing logs or acts on it today. The key becomes **(one
address, email)** — the email alone in practice — and ten wrong passwords
from anyone lock that account for everyone for 15 minutes — the denial of
service the pair exists to prevent. It gets worse with the per-address
share: 50 wrong logins on 50 made-up emails from anywhere use up the share
of the one address everybody appears to have, and every *new* email is
refused with a 429 until those pairs go stale. The attacker can keep it that
way indefinitely: one attempt on each of the 50 pairs right after they go
stale re-arms them, about 50 requests every 15 minutes.

To check a deployment, open the site in a browser from another machine
(not from the Docker host itself), then within a minute or two, while the
browser still holds its keep-alive connection, list Caddy's connections:

```
docker compose exec caddy netstat -tn
```

The `Foreign Address` column is what Caddy saw. `infra/Caddyfile` has no
`log` directive, so Caddy writes no access log and the connection table is
where to look; `netstat` ships in the `caddy:2` image. The browser machine's
own address means the chain works; `172.x.0.1`, the network's gateway
(`docker network inspect`), means it does not. Checked against `caddy:2`
v2.11.4 with this repository's Caddyfile: a keep-alive connection from a
container on the network showed that container's address, and one made
through the published port from the Docker host's loopback showed the
gateway. A browser on another machine was not part of that check.

The fix is on the deployment side, never by trusting a wider range:

- give Caddy the host's network (`network_mode: host`, then reach `web` and
  `api` through published loopback ports), so it sees real sources;
- or keep the IPv4 NAT path — IPv4-only listener, or IPv6 enabled on the
  Compose network — and `"userland-proxy": false` where that is supported.
  IPv6 clients are keyed on their /64 (#198), so a client rotating source
  addresses inside its own block keeps one lock and one share;
- or, if another proxy or load balancer terminates connections in front of
  Caddy, add its address to Caddy's `trusted_proxies` so the address it
  forwards is kept.

## Reminder notifications: the VAPID key (#306)

Reminders go out by notification by default (Web Push). Every push is
signed with the server's P-256 key (VAPID, RFC 8292), read at start-up:

- **`VAPID_PRIVATE_KEY`** — the raw 32-byte private scalar, unpadded
  base64url (43 characters);
- **`VAPID_SUBJECT`** — a contact for the push services, `mailto:…` or
  `https://…`.

One way to make a key with OpenSSL alone: the scalar is the 32 bytes that
follow the 7-byte header of the SEC1 DER encoding.

```
openssl ecparam -name prime256v1 -genkey -noout -outform DER \
  | tail -c +8 | head -c 32 | basenc --base64url | tr -d '='
```

Unset or empty, notifications are off: `GET /account/notifications` hands
out no public key, no device can subscribe, and members whose reminders go
by notification get none — they are warned where they set reminders. Set
but unusable (not 32 bytes, not a valid scalar, a subject that is not a
`mailto:`/`https:` URI), the API refuses to start.

**Keep the key.** Each browser subscription is bound to the public key it
was made with. After a new key, the push services refuse every push to the
devices subscribed before it (401/403), which the worker counts as
failures: those devices get no reminder, and their members see no warning,
since the devices are still on record. Each device recovers when its member
next opens a page carrying the notification block with the permission
granted — the page sees the subscription was made with another key, drops
it and subscribes again — or is forgotten once it has failed 20 times in a
row over 7 days (`notifications::push::MAX_CONSECUTIVE_FAILURES`,
`MIN_FAILING_DAYS`), after which the « no device » warning shows. A browser
that does not expose a subscription's key keeps the old subscription and
only recovers the second way.

## Android app notifications: the FCM configuration (#1002, #1003)

The Android app has no Web Push: its device is pushed through Firebase
Cloud Messaging, and registers its FCM token with
`POST /account/fcm-tokens` (`DELETE` on sign-out). The server reads at
start-up:

- **`FCM_PROJECT_ID`** — the Firebase project's id (a Google Cloud project
  id: 6 to 30 lowercase letters, digits or hyphens);
- **`FCM_SERVICE_ACCOUNT_FILE`** — the path of the service account's JSON
  key, as Google Cloud's console gives it, the credential the pushes are
  sent with. The account needs the « Firebase Cloud Messaging API Admin »
  role. The file is read at start-up and its key signs once there.

Both unset or empty, the app's notifications are off: a token is refused
with 409 `fcm_not_configured`, nothing is sent by FCM; browsers are
unaffected. One set without the other, a malformed id, a missing file, a
file that is not a service account's key or a key that cannot sign, the
API refuses to start.

The agenda changes, the budget alerts and the expiry recap are pushed to
each `fcm` device of a member whose channel includes notifications, by
FCM's HTTP v1 API (`notifications::fcm`), as the service account: an
access token is fetched from Google's token endpoint and kept until a
minute before it expires. The message is data only — the kind and the
opaque ids of the notification centre's entries, no text — and is not
encrypted for the device. The reminders are not sent by FCM: the app
schedules them on the phone (#668). A device FCM answers `UNREGISTERED`
(or 404) is forgotten; other failures count as a browser's do.

## Barcode scan: Open Food Facts (#402)

`POST /groups/:id/stock-items/scan` asks Open Food Facts for the product
behind a code, from the server, at `https://world.openfoodfacts.org` unless
**`OPENFOODFACTS_BASE_URL`** says otherwise (unset or empty: the default).
Nothing else to configure: no key, no account. The reads are limited to
`stocks::openfoodfacts::RATE_LIMIT` per minute from the whole server,
every replica included (#428), and
answers are cached in `off_products` (`CACHE_TTL`, `MISS_TTL`). Unreachable,
throttled or failing, the scan answers without a product and the page
offers the manual form.

## School holidays: Éducation nationale open data (#563)

`jobs::school_holidays` reads the periods of zones A, B and C for the
current school year and the next from the `fr-en-calendrier-scolaire`
dataset, at `https://data.education.gouv.fr` unless
**`SCHOOL_CALENDAR_BASE_URL`** says otherwise (unset or empty: the default),
at start-up and then once a day, and writes them over the cached ones of
those years in `school_holidays`. No key, no account, nothing personal in
the request. Unreachable, failing or answering in an unexpected shape, the
pass logs an error and the cache keeps what it had.

## Probes and stopping (#424)

Two routes for an orchestrator, outside every guard (no session, no origin
or body check, no limit) and silent in the journal:

- **`GET /healthz`** — the process answers, without any I/O. Still 200
  while the process stops.
- **`GET /readyz`** — 200 when the runtime pool reaches Postgres within
  `health::READY_DB_TIMEOUT` (2 s), 503 otherwise and from the moment the
  process starts stopping. No body either way. A probe on it needs a
  `timeoutSeconds` above those 2 s (Kubernetes defaults to 1 s); the same
  holds for apps/web's `/readyz`, which waits 2 s for apps/api.

On SIGTERM (or Ctrl-C), the process stops accepting connections, `/readyz`
turns 503, the requests in flight finish, and every Messagerie WebSocket
gets a Close frame (1001, `server_shutdown`) — the page reconnects as on
any close. All of it within **`SHUTDOWN_GRACE_SECONDS`** (whole seconds, at
least 1; unset: 25, under Kubernetes' default 30 s
`terminationGracePeriodSeconds`); past it the process exits with whatever
is still open. A malformed value refuses to start. Docker Compose kills a
container 10 s after SIGTERM unless `stop_grace_period` says otherwise, so
under `infra/docker-compose.yml` a stop is cut at 10 s whatever this says.
apps/web reads the same variable and stops the same way, minus the
WebSockets it does not have.

## API documentation: OpenAPI and Swagger UI (#626)

**`API_DOCS_ENABLED`** — `true` serves the documentation, any other value
or none leaves it off (the default; a value other than `true`, `false` or
empty is logged as a warning at startup). Off, its routes do not exist and
answer 404 like any unknown route: the inventory of the routes is not
published where it is not wanted (OWASP API9). `infra/.env.example` turns it
on for the local stack; `infra/generate-env.sh` leaves it off.

- **`GET /openapi.json`** — the OpenAPI 3.1 spec, generated from the
  handlers' `#[utoipa::path]` annotations (`src/api_docs`). The session
  cookie is its `session_cookie` security scheme, under the name this
  process gives it (`__Host-session_id` behind `SECURE_COOKIES`).
- **`GET /docs/`** — Swagger UI, served from the binary. Behind Caddy:
  `/api/docs/`, reading `/api/openapi.json`.

Every route of `build_router` is an operation of the spec, and the other
way round, but for the four left out on purpose (Messagerie WebSocket,
`/healthz`, `/readyz`, `/csp-report`): `tests/openapi_flow.rs` reads the
routes from `src/lib.rs` and fails on a route added without its
annotation. It reads the `.route("<path>", get(h).post(h)…)` calls
written in the body of `build_router`, and fails on the other `Router`
methods that register routes there (`nest`, `nest_service`,
`route_service`, `fallback`, `fallback_service`,
`method_not_allowed_fallback`, a `merge` other than `api_docs::router`'s)
and on a method router other than `get`, `post`… (`any`, `on`). It does
not see routes registered outside that body: in
`let r = hidden_routes(); r.route(..)`, the routes `hidden_routes`
registers are not read. A new
handler takes a `#[utoipa::path]` and a line in `api_docs::ApiDoc`'s `paths(...)`; its DTOs derive `utoipa::ToSchema` (in
`apps/shared`, behind the `openapi` feature only apps/api turns on).

Swagger UI comes from the `utoipa-swagger-ui-vendored` crate: the build
downloads nothing (no `curl` to GitHub in `build.rs`), and the archive is
pinned by its checksum in `Cargo.lock`. The page runs under Caddy's CSP as
it is: its initializer is a file, its top bar (an SVG logo carrying a
`<style>` element) is not used, and `src/api_docs/index.css` takes off the
`data:` images of its stylesheet.
