//! End-to-end cover for the retention purge (#138), against a real
//! database.
//!
//! The unit tests in `jobs::retention_purge` pin the durations; what only
//! a real database can show is that each `DELETE` reads the column it
//! should, on the right side of its cutoff, and leaves the rest alone.
//! Every row is seeded one minute on either side of its cutoff.

mod common;

use axum::http::{Method, StatusCode};
use chrono::{DateTime, Duration, Months, Utc};
use common::{
    assert_status, call, drop_prescribed_role, prescribed_role_pool, test_router_with_outbox,
};
use manage_our_home::jobs::retention_purge::{
    anonymise_unverified_authors, purge, purge_receipts, PurgeCounts, ReceiptPurgeCounts,
    RetentionCutoffs,
};
use sqlx::PgPool;
use uuid::Uuid;

async fn insert_user(db: &PgPool, email: &str, deactivated: bool) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO users (email, password_hash, display_name, deactivated_at)
         VALUES ($1, 'not-a-real-hash', $1, CASE WHEN $2 THEN now() END)
         RETURNING id",
    )
    .bind(email)
    .bind(deactivated)
    .fetch_one(db)
    .await
    .unwrap()
}

async fn insert_audit(db: &PgPool, at: DateTime<Utc>, target: &str) {
    sqlx::query(
        "INSERT INTO audit_log (occurred_at, action, target_type, target_id)
         VALUES ($1, 'test', 'test', $2)",
    )
    .bind(at)
    .bind(target)
    .execute(db)
    .await
    .unwrap();
}

/// Returns the row's `token_hash`, its primary key (#335).
async fn insert_token(db: &PgPool, table: &str, user: Uuid, created: DateTime<Utc>) -> Vec<u8> {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "INSERT INTO {table} (user_id, created_at, expires_at, token_hash)
         VALUES ($1, $2, $2 + interval '1 hour', gen_random_bytes(32)) RETURNING token_hash"
    )))
    .bind(user)
    .bind(created)
    .fetch_one(db)
    .await
    .unwrap()
}

async fn insert_invitation(db: &PgPool, group: Uuid, by: Uuid, created: DateTime<Utc>) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO invitations (group_id, invited_email, created_by, created_at, expires_at,
                                  token_hash)
         VALUES ($1, 'tiers@example.test', $2, $3, $3 + interval '7 days',
                 gen_random_bytes(32)) RETURNING id",
    )
    .bind(group)
    .bind(by)
    .bind(created)
    .fetch_one(db)
    .await
    .unwrap()
}

async fn insert_session(
    db: &PgPool,
    user: Uuid,
    last_seen: DateTime<Utc>,
    expires: DateTime<Utc>,
    revoked: bool,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO sessions (user_id, last_seen_at, expires_at, revoked_at, token_hash)
         VALUES ($1, $2, $3, CASE WHEN $4 THEN now() END, gen_random_bytes(32)) RETURNING id",
    )
    .bind(user)
    .bind(last_seen)
    .bind(expires)
    .bind(revoked)
    .fetch_one(db)
    .await
    .unwrap()
}

async fn ids(db: &PgPool, sql: &'static str) -> Vec<Uuid> {
    sqlx::query_scalar(sql).fetch_all(db).await.unwrap()
}

#[sqlx::test]
async fn each_table_loses_exactly_the_rows_past_their_retention(db: PgPool) {
    let now = Utc::now();
    let minute = Duration::minutes(1);
    let live = insert_user(&db, "live@example.test", false).await;
    let deactivated = insert_user(&db, "deactivated@example.test", true).await;
    let group: Uuid =
        sqlx::query_scalar("INSERT INTO groups (name, created_by) VALUES ('G', $1) RETURNING id")
            .bind(live)
            .fetch_one(&db)
            .await
            .unwrap();

    let six_months_ago = now.checked_sub_months(Months::new(6)).unwrap();
    insert_audit(&db, six_months_ago - minute, "old").await;
    insert_audit(&db, six_months_ago + minute, "recent").await;

    insert_token(
        &db,
        "email_verification_tokens",
        live,
        now - Duration::hours(48) - minute,
    )
    .await;
    let verif_kept = insert_token(
        &db,
        "email_verification_tokens",
        live,
        now - Duration::hours(48) + minute,
    )
    .await;
    insert_token(
        &db,
        "password_reset_tokens",
        live,
        now - Duration::hours(1) - minute,
    )
    .await;
    let reset_kept = insert_token(
        &db,
        "password_reset_tokens",
        live,
        now - Duration::hours(1) + minute,
    )
    .await;

    insert_invitation(&db, group, live, now - Duration::days(30) - minute).await;
    let inv_kept = insert_invitation(&db, group, live, now - Duration::days(30) + minute).await;

    // #534: the notification centre keeps 30 days, read or not.
    let mut notif_kept = Uuid::nil();
    for (created, read) in [
        (now - Duration::days(30) - minute, false),
        (now - Duration::days(30) + minute, true),
    ] {
        notif_kept = sqlx::query_scalar(
            "INSERT INTO notifications (user_id, group_id, kind, body, created_at, read_at)
             VALUES ($1, $2, 'message', 'Nouveau message.', $3,
                     CASE WHEN $4 THEN now() END)
             RETURNING id",
        )
        .bind(live)
        .bind(group)
        .bind(created)
        .bind(read)
        .fetch_one(&db)
        .await
        .unwrap();
    }

    let far = now + Duration::days(20);
    let idle_edge = now - Duration::days(7);
    // Gone: revoked, expired, idle past the timeout, deactivated account.
    insert_session(&db, live, now, far, true).await;
    insert_session(&db, live, now - Duration::hours(2), now - minute, false).await;
    insert_session(&db, live, idle_edge - minute, far, false).await;
    insert_session(&db, deactivated, now, far, false).await;
    // Kept: active, one minute short of idle, one minute short of expiry.
    let s_active = insert_session(&db, live, now, far, false).await;
    let s_almost_idle = insert_session(&db, live, idle_edge + minute, far, false).await;
    let s_almost_expired = insert_session(&db, live, now, now + minute, false).await;

    // #427: the login lock's counters live half an hour at most.
    let half_hour = Duration::minutes(30);
    for (byte, started) in [
        ("aa", now - half_hour - minute),
        ("bb", now - half_hour + minute),
    ] {
        sqlx::query(
            "INSERT INTO login_throttle (scope, pair, attempts, window_start)
             VALUES (decode(repeat($1, 32), 'hex'), decode(repeat($1, 32), 'hex'), 1, $2)",
        )
        .bind(byte)
        .bind(started)
        .execute(&db)
        .await
        .unwrap();
    }

    // #428: a sliding-window row goes once its newest admission is ten
    // minutes old (its window in `rate_limit::LIMITS`), whatever older ones it
    // holds; a CSP counter once its quarter-hour window is over.
    let ten_minutes = Duration::minutes(10);
    for (byte, admitted) in [
        ("aa", vec![now - half_hour, now - ten_minutes - minute]),
        ("bb", vec![now - half_hour, now - ten_minutes + minute]),
    ] {
        sqlx::query(
            "INSERT INTO rate_limit_log (kind, bucket, admitted)
             VALUES ('recipe_import', decode(repeat($1, 32), 'hex'), $2)",
        )
        .bind(byte)
        .bind(admitted)
        .execute(&db)
        .await
        .unwrap();
    }
    let quarter_hour = Duration::minutes(15);
    for (byte, started) in [
        ("aa", now - quarter_hour - minute),
        ("bb", now - quarter_hour + minute),
    ] {
        sqlx::query(
            "INSERT INTO csp_report_throttle (scope, requests, window_start)
             VALUES (decode(repeat($1, 32), 'hex'), 1, $2)",
        )
        .bind(byte)
        .bind(started)
        .execute(&db)
        .await
        .unwrap();
    }

    let counts = purge(&db, RetentionCutoffs::at(now)).await.unwrap();

    assert_eq!(
        counts,
        PurgeCounts {
            audit_log: 1,
            email_verification_tokens: 1,
            unverified_accounts: 0,
            password_reset_tokens: 1,
            invitations: 1,
            sessions: 4,
            notifications: 1,
            login_throttle: 1,
            rate_limit_log: 1,
            csp_report_throttle: 1,
            library_reports_lapsed: 0,
            library_reports: 0,
        }
    );
    for (table, query) in [
        (
            "rate_limit_log",
            "SELECT encode(bucket, 'hex') FROM rate_limit_log",
        ),
        (
            "csp_report_throttle",
            "SELECT encode(scope, 'hex') FROM csp_report_throttle",
        ),
    ] {
        let left: Vec<String> = sqlx::query_scalar(query).fetch_all(&db).await.unwrap();
        assert_eq!(left, vec!["bb".repeat(32)], "{table}");
    }
    let throttle_left: Vec<String> =
        sqlx::query_scalar("SELECT encode(scope, 'hex') FROM login_throttle")
            .fetch_all(&db)
            .await
            .unwrap();
    assert_eq!(throttle_left, vec!["bb".repeat(32)]);
    let audit: Vec<String> = sqlx::query_scalar("SELECT target_id FROM audit_log")
        .fetch_all(&db)
        .await
        .unwrap();
    assert_eq!(audit, vec!["recent".to_string()]);
    let verif_left: Vec<Vec<u8>> =
        sqlx::query_scalar("SELECT token_hash FROM email_verification_tokens")
            .fetch_all(&db)
            .await
            .unwrap();
    assert_eq!(verif_left, vec![verif_kept]);
    let reset_left: Vec<Vec<u8>> =
        sqlx::query_scalar("SELECT token_hash FROM password_reset_tokens")
            .fetch_all(&db)
            .await
            .unwrap();
    assert_eq!(reset_left, vec![reset_kept]);
    assert_eq!(ids(&db, "SELECT id FROM invitations").await, vec![inv_kept]);
    assert_eq!(
        ids(&db, "SELECT id FROM notifications").await,
        vec![notif_kept]
    );
    let mut sessions = ids(&db, "SELECT id FROM sessions").await;
    sessions.sort();
    let mut expected = vec![s_active, s_almost_idle, s_almost_expired];
    expected.sort();
    assert_eq!(sessions, expected);
}

/// #570: each sliding-window limit is purged on its own window. A recipe
/// import row goes once its newest admission is ten minutes old, an Open
/// Food Facts row once its newest read is a minute old; an "account exists"
/// notice row, counted over a day, stays until its newest notice is a day
/// old.
#[sqlx::test]
async fn each_sliding_limit_is_purged_on_its_own_window(db: PgPool) {
    let now = Utc::now();
    let minute = Duration::minutes(1);
    for (kind, byte, newest) in [
        ("recipe_import", "aa", now - Duration::minutes(10) - minute),
        ("recipe_import", "bb", now - Duration::minutes(10) + minute),
        (
            "account_exists_notice",
            "cc",
            now - Duration::days(1) - minute,
        ),
        (
            "account_exists_notice",
            "dd",
            now - Duration::days(1) + minute,
        ),
        ("account_exists_notice", "ee", now - Duration::minutes(11)),
        ("openfoodfacts", "ff", now - Duration::seconds(61)),
        ("openfoodfacts", "ab", now - Duration::seconds(30)),
    ] {
        sqlx::query(
            "INSERT INTO rate_limit_log (kind, bucket, admitted)
             VALUES ($1, decode(repeat($2, 32), 'hex'), $3)",
        )
        .bind(kind)
        .bind(byte)
        .bind(vec![now - Duration::days(2), newest])
        .execute(&db)
        .await
        .unwrap();
    }

    let counts = purge(&db, RetentionCutoffs::at(now)).await.unwrap();

    assert_eq!(counts.rate_limit_log, 3);
    let mut left: Vec<String> = sqlx::query_scalar(
        "SELECT kind || ':' || encode(substr(bucket, 1, 1), 'hex') FROM rate_limit_log",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    left.sort();
    assert_eq!(
        left,
        [
            "account_exists_notice:dd",
            "account_exists_notice:ee",
            "openfoodfacts:ab",
            "recipe_import:bb"
        ]
    );
}

async fn register(router: &axum::Router, email: &str) {
    let response = call(
        router,
        Method::POST,
        "/auth/register",
        None,
        Some(serde_json::json!({
            "email": email, "password": "a-long-password1", "display_name": "Inscrit",
            "declares_minimum_age": true, "accepts_terms": true
        })),
    )
    .await;
    assert_status(&response, StatusCode::CREATED);
}

/// Dates an account's creation, and its verification tokens with it.
async fn backdate(db: &PgPool, email: &str, created: DateTime<Utc>) -> Uuid {
    let id: Uuid =
        sqlx::query_scalar("UPDATE users SET created_at = $2 WHERE email = $1 RETURNING id")
            .bind(email)
            .bind(created)
            .fetch_one(db)
            .await
            .unwrap();
    sqlx::query("UPDATE email_verification_tokens SET created_at = $2 WHERE user_id = $1")
        .bind(id)
        .bind(created)
        .execute(db)
        .await
        .unwrap();
    id
}

async fn user_ids(db: &PgPool, email: &str) -> Vec<Uuid> {
    sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(email)
        .fetch_all(db)
        .await
        .unwrap()
}

/// #834: an account whose address nobody confirmed goes a week after its
/// creation — a link mailed since does not push that back —, and its
/// address registers again as a new account. A verified account goes
/// nowhere, nor does an unverified one that shows any use or that the
/// account purge owns.
#[sqlx::test]
async fn an_unverified_account_goes_a_week_after_its_creation(db: PgPool) {
    let (router, _outbox) = test_router_with_outbox(db.clone());
    let now = Utc::now();
    let minute = Duration::minutes(1);
    let week = Duration::days(7);
    let long_ago = now - Duration::days(400);

    register(&router, "gone@example.test").await;
    let gone = backdate(&db, "gone@example.test", now - week - minute).await;

    // Created a minute short of the week; its first link is long expired,
    // so a resend mails a fresh one now.
    register(&router, "resent@example.test").await;
    let resent = backdate(&db, "resent@example.test", now - week + minute).await;
    let resend = call(
        &router,
        Method::POST,
        "/auth/verify-email/resend",
        None,
        Some(serde_json::json!({"email": "resent@example.test"})),
    )
    .await;
    assert_status(&resend, StatusCode::OK);
    let fresh_tokens: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM email_verification_tokens WHERE user_id = $1 AND created_at > $2",
    )
    .bind(resent)
    .bind(now - minute)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(fresh_tokens, 1, "the resend mailed no fresh link");

    register(&router, "verified@example.test").await;
    let verified = backdate(&db, "verified@example.test", long_ago).await;
    sqlx::query("UPDATE users SET email_verified = true WHERE id = $1")
        .bind(verified)
        .execute(&db)
        .await
        .unwrap();

    // Unverified and old, but used, or owned by the account purge.
    let google = insert_user(&db, "google@example.test", false).await;
    sqlx::query(
        "INSERT INTO oauth_identities (user_id, provider, provider_user_id)
         VALUES ($1, 'google', 'sub-1')",
    )
    .bind(google)
    .execute(&db)
    .await
    .unwrap();
    let member = insert_user(&db, "member@example.test", false).await;
    let group: Uuid =
        sqlx::query_scalar("INSERT INTO groups (name, created_by) VALUES ('G', $1) RETURNING id")
            .bind(verified)
            .fetch_one(&db)
            .await
            .unwrap();
    sqlx::query(
        "INSERT INTO group_members (group_id, user_id, role)
         VALUES ($1, $2, 'owner'), ($1, $3, 'standard')",
    )
    .bind(group)
    .bind(verified)
    .bind(member)
    .execute(&db)
    .await
    .unwrap();
    let invited = insert_user(&db, "invited@example.test", false).await;
    let invitation = insert_invitation(&db, group, verified, now).await;
    sqlx::query("UPDATE invitations SET consumed_at = now(), consumed_by = $2 WHERE id = $1")
        .bind(invitation)
        .bind(invited)
        .execute(&db)
        .await
        .unwrap();
    let deactivated = insert_user(&db, "deactivated@example.test", true).await;
    let purged = insert_user(&db, "purged@example.test", false).await;
    sqlx::query("UPDATE users SET deleted_at = now() WHERE id = $1")
        .bind(purged)
        .execute(&db)
        .await
        .unwrap();
    for id in [google, member, invited, deactivated, purged] {
        sqlx::query("UPDATE users SET created_at = $2 WHERE id = $1")
            .bind(id)
            .bind(long_ago)
            .execute(&db)
            .await
            .unwrap();
    }

    let counts = purge(&db, RetentionCutoffs::at(now)).await.unwrap();
    assert_eq!(counts.unverified_accounts, 1);
    assert!(user_ids(&db, "gone@example.test").await.is_empty());
    let mut left = ids(&db, "SELECT id FROM users").await;
    left.sort();
    let mut expected = vec![
        resent,
        verified,
        google,
        member,
        invited,
        deactivated,
        purged,
    ];
    expected.sort();
    assert_eq!(left, expected);

    // Two minutes on, the week is up for `resent` too, however fresh its
    // link: counted from the creation, not from the last mail.
    let later = purge(&db, RetentionCutoffs::at(now + minute * 2))
        .await
        .unwrap();
    assert_eq!(later.unverified_accounts, 1);
    assert!(user_ids(&db, "resent@example.test").await.is_empty());

    // The address is free again: registering it makes a new account.
    register(&router, "gone@example.test").await;
    let again = user_ids(&db, "gone@example.test").await;
    assert_eq!(again.len(), 1);
    assert_ne!(again[0], gone);
    let fresh: (bool, DateTime<Utc>) =
        sqlx::query_as("SELECT email_verified, created_at FROM users WHERE id = $1")
            .bind(again[0])
            .fetch_one(&db)
            .await
            .unwrap();
    assert!(!fresh.0, "a new account starts unverified");
    assert!(fresh.1 > now - minute, "a new account, not the old row");
}

/// #1048: `receipts.uploaded_by` has no `ON DELETE` (0073), so deleting
/// an account that uploaded a receipt fails, and with it the whole pass,
/// every hour. Such an account has been used: it is kept, its receipt
/// with it, and the pass goes on with the rest.
#[sqlx::test]
async fn an_unverified_account_that_uploaded_a_receipt_is_kept(db: PgPool) {
    let now = Utc::now();
    let long_ago = now - Duration::days(400);
    let owner = insert_user(&db, "owner@example.test", false).await;
    let uploader = insert_user(&db, "uploader@example.test", false).await;
    insert_user(&db, "gone@example.test", false).await;
    sqlx::query("UPDATE users SET email_verified = (id = $1), created_at = $2")
        .bind(owner)
        .bind(long_ago)
        .execute(&db)
        .await
        .unwrap();
    let group: Uuid =
        sqlx::query_scalar("INSERT INTO groups (name, created_by) VALUES ('G', $1) RETURNING id")
            .bind(owner)
            .fetch_one(&db)
            .await
            .unwrap();
    // Uploaded while a member, the membership since gone.
    sqlx::query(
        "INSERT INTO receipts (group_id, uploaded_by, storage_key, mime_type, size_bytes) \
         VALUES ($1, $2, 'receipts/kept.jpg', 'image/jpeg', 1000)",
    )
    .bind(group)
    .bind(uploader)
    .execute(&db)
    .await
    .unwrap();

    let counts = purge(&db, RetentionCutoffs::at(now)).await.unwrap();
    assert_eq!(counts.unverified_accounts, 1);
    assert!(user_ids(&db, "gone@example.test").await.is_empty());
    let mut left = ids(&db, "SELECT id FROM users").await;
    left.sort();
    let mut expected = vec![owner, uploader];
    expected.sort();
    assert_eq!(left, expected);
    let receipts: i64 = sqlx::query_scalar("SELECT count(*) FROM receipts WHERE uploaded_by = $1")
        .bind(uploader)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(receipts, 1);
}

/// #1042 (user's decision of 2026-12-02): the keys from the personal rows
/// onto `users` had no `ON DELETE`, so an unverified account that had sent
/// an invitation, set up a calendar import or acted in the audit log while
/// a member failed the `DELETE`, and the whole pass with it. Since 0075
/// those rows go with the account. One that authored content shared with
/// a family is not deleted: that content stays, and its keys keep no
/// `ON DELETE` — it is anonymised instead (#1068, below).
#[sqlx::test]
async fn an_unverified_former_member_goes_with_its_personal_rows_unless_it_authored(db: PgPool) {
    let now = Utc::now();
    let long_ago = now - Duration::days(400);
    let owner = insert_user(&db, "owner@example.test", false).await;
    let personal = insert_user(&db, "personal@example.test", false).await;
    let author = insert_user(&db, "author@example.test", false).await;
    sqlx::query("UPDATE users SET email_verified = (id = $1), created_at = $2")
        .bind(owner)
        .bind(long_ago)
        .execute(&db)
        .await
        .unwrap();
    let group: Uuid =
        sqlx::query_scalar("INSERT INTO groups (name, created_by) VALUES ('G', $1) RETURNING id")
            .bind(owner)
            .fetch_one(&db)
            .await
            .unwrap();
    // Written while a member, the memberships since gone.
    let invitation = insert_invitation(&db, group, personal, now).await;
    sqlx::query(
        "INSERT INTO calendar_imports (group_id, created_by, label, feed_url)
         VALUES ($1, $2, 'Agenda', '\\x00'::bytea)",
    )
    .bind(group)
    .bind(personal)
    .execute(&db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO audit_log (actor_user_id, action, target_type, target_id)
         VALUES ($1, 'member_removed', 'group', $2::text)",
    )
    .bind(personal)
    .bind(group)
    .execute(&db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO budget_entries (group_id, created_by, name, amount_cents)
         VALUES ($1, $2, 'Pain', 120)",
    )
    .bind(group)
    .bind(author)
    .execute(&db)
    .await
    .unwrap();

    let counts = purge(&db, RetentionCutoffs::at(now)).await.unwrap();
    assert_eq!(counts.unverified_accounts, 1);
    let mut left = ids(&db, "SELECT id FROM users").await;
    left.sort();
    let mut expected = vec![owner, author];
    expected.sort();
    assert_eq!(left, expected);
    for (table, sql) in [
        (
            "invitations",
            "SELECT count(*) FROM invitations WHERE id = $1",
        ),
        (
            "calendar_imports",
            "SELECT count(*) FROM calendar_imports WHERE group_id = $1",
        ),
        (
            "audit_log",
            "SELECT count(*) FROM audit_log WHERE target_id = $1::text",
        ),
    ] {
        let id = if table == "invitations" {
            invitation
        } else {
            group
        };
        let n: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .fetch_one(&db)
            .await
            .unwrap();
        assert_eq!(n, 0, "{table}");
    }
    let expenses: i64 =
        sqlx::query_scalar("SELECT count(*) FROM budget_entries WHERE created_by = $1")
            .bind(author)
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(expenses, 1, "the author's content stays");
}

/// #1042: every key onto `users` with no `ON DELETE` — read from the
/// catalog, not listed by hand — would fail the `DELETE` of an unverified
/// account that a row names, and the whole pass with it. For each, an
/// unverified account named by one row behind it is kept and the pass
/// succeeds: `AccountForRetention::shared_content_author` checks them all.
/// The anonymisation that follows (#1068) takes that account, and the row
/// behind the key still names it. A new key of that kind fails here until
/// that check and the seeds below name it.
#[sqlx::test]
async fn every_key_onto_users_without_on_delete_keeps_the_account_it_names(db: PgPool) {
    let storage = common::test_state(db.clone()).storage;
    let now = Utc::now();
    let long_ago = now - Duration::days(400);
    let owner = insert_user(&db, "owner@example.test", false).await;
    sqlx::query("UPDATE users SET email_verified = true, created_at = $2 WHERE id = $1")
        .bind(owner)
        .bind(long_ago)
        .execute(&db)
        .await
        .unwrap();
    let group: Uuid =
        sqlx::query_scalar("INSERT INTO groups (name, created_by) VALUES ('G', $1) RETURNING id")
            .bind(owner)
            .fetch_one(&db)
            .await
            .unwrap();
    let event: Uuid = sqlx::query_scalar(
        "INSERT INTO events (group_id, created_by, title, starts_at, ends_at)
         VALUES ($1, $2, 'Courses', now(), now()) RETURNING id",
    )
    .bind(group)
    .bind(owner)
    .fetch_one(&db)
    .await
    .unwrap();
    let recipe: Uuid = sqlx::query_scalar(
        "INSERT INTO recipes (group_id, created_by, name) VALUES ($1, $2, 'Soupe') RETURNING id",
    )
    .bind(group)
    .bind(owner)
    .fetch_one(&db)
    .await
    .unwrap();

    // `a` NO ACTION, `r` RESTRICT: the two that refuse the `DELETE`.
    let keys: Vec<(String, String)> = sqlx::query_as(
        "SELECT c.conrelid::regclass::text, a.attname::text
         FROM pg_constraint c
         JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = ANY (c.conkey)
         WHERE c.contype = 'f' AND c.confrelid = 'users'::regclass
           AND c.confdeltype IN ('a', 'r')
         ORDER BY 1, 2",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert!(!keys.is_empty());

    for (table, column) in &keys {
        let key = format!("{table}.{column}");
        // $1 the family, $2 the unverified account, $3 an event, $4 a recipe.
        let seed = match key.as_str() {
            "budget_entries.created_by" => {
                "INSERT INTO budget_entries (group_id, created_by, name, amount_cents)
                 VALUES ($1, $2, 'Pain', 120)"
            }
            "event_attachments.uploaded_by" => {
                "INSERT INTO event_attachments (event_id, uploaded_by, storage_key, filename,
                                                mime_type, size_bytes)
                 VALUES ($3, $2, 'attachments/' || gen_random_uuid(), 'a.pdf',
                         'application/pdf', 1)"
            }
            "event_occurrence_completions.completed_by" => {
                "INSERT INTO event_occurrence_completions (event_id, completed_by, occurrence_at)
                 VALUES ($3, $2, now())"
            }
            "events.created_by" => {
                "INSERT INTO events (group_id, created_by, title, starts_at, ends_at)
                 VALUES ($1, $2, 'Dentiste', now(), now())"
            }
            "grocery_items.created_by" => {
                "INSERT INTO grocery_items (group_id, created_by, name) VALUES ($1, $2, 'Lait')"
            }
            "groups.created_by" => "INSERT INTO groups (name, created_by) VALUES ('H', $2)",
            "meal_history.created_by" => {
                "INSERT INTO meal_history (group_id, created_by, recipe_id) VALUES ($1, $2, $4)"
            }
            "messages.created_by" => {
                "INSERT INTO messages (group_id, created_by, content) VALUES ($1, $2, '\\x00')"
            }
            "recipe_selections.created_by" => {
                "INSERT INTO recipe_selections (group_id, created_by, recipe_id)
                 VALUES ($1, $2, $4)"
            }
            "recipes.created_by" => {
                "INSERT INTO recipes (group_id, created_by, name) VALUES ($1, $2, 'Tarte')"
            }
            "stock_items.created_by" => {
                "INSERT INTO stock_items (group_id, created_by, name) VALUES ($1, $2, 'Riz')"
            }
            _ => panic!(
                "{key} refuses the deletion of the account it names: have \
                 `shared_content_author` check it, or give it an ON DELETE, then seed it here"
            ),
        };
        let email = format!("{key}@example.test");
        let author = insert_user(&db, &email, false).await;
        sqlx::query("UPDATE users SET created_at = $2 WHERE id = $1")
            .bind(author)
            .bind(long_ago)
            .execute(&db)
            .await
            .unwrap();
        sqlx::query(sqlx::AssertSqlSafe(seed))
            .bind(group)
            .bind(author)
            .bind(event)
            .bind(recipe)
            .execute(&db)
            .await
            .unwrap_or_else(|e| panic!("seeding {key}: {e}"));

        let counts = purge(&db, RetentionCutoffs::at(now))
            .await
            .unwrap_or_else(|e| panic!("{key}: the pass failed: {e:?}"));
        assert_eq!(counts.unverified_accounts, 0, "{key}");
        assert_eq!(user_ids(&db, &email).await, [author], "{key}");

        let anonymised = anonymise_unverified_authors(&db, &storage, RetentionCutoffs::at(now))
            .await
            .unwrap_or_else(|e| panic!("{key}: the anonymisation failed: {e:?}"));
        assert_eq!(anonymised, 1, "{key}");
        assert!(
            user_ids(&db, &email).await.is_empty(),
            "{key}: address kept"
        );
        let kept: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM {table} WHERE {column} = $1"
        )))
        .bind(author)
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(
            kept, 1,
            "{key}: the content stays, under the anonymised row"
        );
    }
}

/// The state of an account the anonymisation reads back.
async fn account(db: &PgPool, id: Uuid) -> (String, String, bool, bool, bool) {
    sqlx::query_as(
        "SELECT email, display_name, password_hash IS NULL, avatar_key IS NULL,
                deleted_at IS NOT NULL
         FROM users WHERE id = $1",
    )
    .bind(id)
    .fetch_one(db)
    .await
    .unwrap()
}

/// #1068 (user's decision of 2026-12-04): an unverified account past its
/// week that authored content shared with a family cannot be deleted; it is
/// anonymised as `account_purge` does — address, name, hash, photo,
/// receipts and sessions gone — and its content stays with the family,
/// under « Utilisateur supprimé ». Its address registers again. One within
/// the week, a verified author, a member, a Google account and a
/// deactivated one keep their fate.
#[sqlx::test]
async fn an_unverified_author_is_anonymised_a_week_after_its_creation(db: PgPool) {
    let (router, _outbox) = test_router_with_outbox(db.clone());
    let storage = common::test_state(db.clone()).storage;
    let now = Utc::now();
    let minute = Duration::minutes(1);
    let week = Duration::days(7);
    let long_ago = now - Duration::days(400);
    let (group, _) = receipt_family(&db).await;

    let mut authors = Vec::new();
    for email in [
        "gone@example.test",
        "recent@example.test",
        "verified@example.test",
        "member@example.test",
        "google@example.test",
        "deactivated@example.test",
    ] {
        let id = insert_user(&db, email, email.starts_with("deactivated")).await;
        sqlx::query(
            "UPDATE users SET created_at = $2, avatar_key = 'avatars/' || id WHERE id = $1",
        )
        .bind(id)
        .bind(long_ago)
        .execute(&db)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO budget_entries (group_id, created_by, name, amount_cents)
             VALUES ($1, $2, 'Pain', 120)",
        )
        .bind(group)
        .bind(id)
        .execute(&db)
        .await
        .unwrap();
        authors.push(id);
    }
    let [gone, recent, verified, member, google, deactivated] = authors[..] else {
        unreachable!()
    };
    sqlx::query("UPDATE users SET created_at = $2 WHERE id = $1")
        .bind(gone)
        .bind(now - week - minute)
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET created_at = $2 WHERE id = $1")
        .bind(recent)
        .bind(now - week + minute)
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("UPDATE users SET email_verified = true WHERE id = $1")
        .bind(verified)
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("INSERT INTO group_members (group_id, user_id, role) VALUES ($1, $2, 'standard')")
        .bind(group)
        .bind(member)
        .execute(&db)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO oauth_identities (user_id, provider, provider_user_id)
         VALUES ($1, 'google', 'sub-1')",
    )
    .bind(google)
    .execute(&db)
    .await
    .unwrap();
    // Personal rows of the one that goes: a receipt, a session.
    let (receipt, _) = insert_receipt(&db, group, gone, now - Duration::hours(1), None).await;
    insert_session(&db, gone, now, now + Duration::days(1), false).await;

    let deleted = purge(&db, RetentionCutoffs::at(now)).await.unwrap();
    assert_eq!(deleted.unverified_accounts, 0, "an author is not deleted");
    let anonymised = anonymise_unverified_authors(&db, &storage, RetentionCutoffs::at(now))
        .await
        .unwrap();
    assert_eq!(anonymised, 1);

    let (email, name, no_hash, no_avatar, purged) = account(&db, gone).await;
    assert_eq!(email, format!("deleted-{gone}@deleted.invalid"));
    assert_eq!(name, "Utilisateur supprimé");
    assert!(no_hash && no_avatar && purged);
    let personal: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM receipts WHERE id = $1)
              + (SELECT count(*) FROM sessions WHERE user_id = $2)",
    )
    .bind(receipt)
    .bind(gone)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(personal, 0, "its receipt and session");
    let audit: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_log WHERE action = 'account_purged' AND target_id = $1::text
           AND metadata->>'reason' = 'unverified'",
    )
    .bind(gone)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(audit, 1);

    // Its expense stays with the family, under the anonymised row.
    let family_expenses: Vec<Uuid> = sqlx::query_scalar(
        "SELECT created_by FROM budget_entries WHERE group_id = $1 ORDER BY created_by",
    )
    .bind(group)
    .fetch_all(&db)
    .await
    .unwrap();
    let mut expected = authors.clone();
    expected.sort();
    assert_eq!(family_expenses, expected);

    for (what, id) in [
        ("within the week", recent),
        ("verified", verified),
        ("member", member),
        ("google", google),
        ("deactivated", deactivated),
    ] {
        let (email, _, no_hash, no_avatar, purged) = account(&db, id).await;
        assert!(email.ends_with("@example.test"), "{what}: {email}");
        assert!(!no_hash && !no_avatar && !purged, "{what}");
    }

    // A second pass finds nothing left to do.
    let again = anonymise_unverified_authors(&db, &storage, RetentionCutoffs::at(now))
        .await
        .unwrap();
    assert_eq!(again, 0);

    // The address is free again: registering it makes a new account.
    register(&router, "gone@example.test").await;
    let fresh = user_ids(&db, "gone@example.test").await;
    assert_eq!(fresh.len(), 1);
    assert_ne!(fresh[0], gone);
}

/// `group_members` and `receipts` are under a forced RLS policy: on a role
/// that does not bypass it, the anonymisation refuses rather than stamp an
/// account purged with its rows left in place.
#[sqlx::test]
async fn the_anonymisation_refuses_a_role_that_does_not_bypass_rls(db: PgPool) {
    let now = Utc::now();
    let (group, _) = receipt_family(&db).await;
    let author = insert_user(&db, "author@example.test", false).await;
    sqlx::query("UPDATE users SET created_at = $2 WHERE id = $1")
        .bind(author)
        .bind(now - Duration::days(400))
        .execute(&db)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO budget_entries (group_id, created_by, name, amount_cents)
         VALUES ($1, $2, 'Pain', 120)",
    )
    .bind(group)
    .bind(author)
    .execute(&db)
    .await
    .unwrap();
    let storage = common::test_state(db.clone()).storage;
    let (role, app_db) = prescribed_role_pool(&db).await;

    let result = anonymise_unverified_authors(&app_db, &storage, RetentionCutoffs::at(now)).await;
    drop_prescribed_role(&db, app_db, &role).await;

    assert!(result.is_err(), "{result:?}");
    assert!(
        !account(&db, author).await.4,
        "the account was left as it was"
    );
}

/// An invitation an account accepted keeps its row when the account goes,
/// without its name (0075's `SET NULL`).
#[sqlx::test]
async fn an_invitation_loses_the_name_of_the_account_deleted_that_accepted_it(db: PgPool) {
    let owner = insert_user(&db, "owner@example.test", false).await;
    let gone = insert_user(&db, "gone@example.test", false).await;
    let group: Uuid =
        sqlx::query_scalar("INSERT INTO groups (name, created_by) VALUES ('G', $1) RETURNING id")
            .bind(owner)
            .fetch_one(&db)
            .await
            .unwrap();
    let invitation = insert_invitation(&db, group, owner, Utc::now()).await;
    sqlx::query("UPDATE invitations SET consumed_at = now(), consumed_by = $2 WHERE id = $1")
        .bind(invitation)
        .bind(gone)
        .execute(&db)
        .await
        .unwrap();

    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(gone)
        .execute(&db)
        .await
        .unwrap();

    let consumed_by: Option<Option<Uuid>> =
        sqlx::query_scalar("SELECT consumed_by FROM invitations WHERE id = $1")
            .bind(invitation)
            .fetch_optional(&db)
            .await
            .unwrap();
    assert_eq!(consumed_by, Some(None));
}

/// A receipt (#1042) in `group`, uploaded by `by`, read `created` and
/// imported `imported` (`None`: never validated). Its id and key.
async fn insert_receipt(
    db: &PgPool,
    group: Uuid,
    by: Uuid,
    created: DateTime<Utc>,
    imported: Option<DateTime<Utc>>,
) -> (Uuid, String) {
    sqlx::query_as(
        "INSERT INTO receipts (group_id, uploaded_by, storage_key, mime_type, size_bytes,
                               created_at, imported_at)
         VALUES ($1, $2, 'receipts/' || $1 || '/' || gen_random_uuid(), 'image/jpeg', 6,
                 $3, $4)
         RETURNING id, storage_key",
    )
    .bind(group)
    .bind(by)
    .bind(created)
    .bind(imported)
    .fetch_one(db)
    .await
    .unwrap()
}

/// A family and its verified owner, for the receipts below.
async fn receipt_family(db: &PgPool) -> (Uuid, Uuid) {
    let owner = insert_user(db, "owner@example.test", false).await;
    sqlx::query("UPDATE users SET email_verified = true WHERE id = $1")
        .bind(owner)
        .execute(db)
        .await
        .unwrap();
    let group: Uuid =
        sqlx::query_scalar("INSERT INTO groups (name, created_by) VALUES ('G', $1) RETURNING id")
            .bind(owner)
            .fetch_one(db)
            .await
            .unwrap();
    (group, owner)
}

/// #1042: a receipt read and never validated goes past 24 hours; one
/// validated with expenses stays, however old; one imported without an
/// expense — or whose expenses were deleted since — goes 30 days after its
/// import (user's decision of 2026-12-02). Their expenses stay.
#[sqlx::test]
async fn receipts_go_past_their_use(db: PgPool) {
    let now = Utc::now();
    let hour = Duration::hours(1);
    let day = Duration::days(1);
    let (group, owner) = receipt_family(&db).await;
    let storage = common::test_state(db.clone()).storage;

    let (stale, _) = insert_receipt(&db, group, owner, now - hour * 25, None).await;
    let (fresh, _) = insert_receipt(&db, group, owner, now - hour, None).await;
    let old = now - day * 400;
    let (proof, _) = insert_receipt(&db, group, owner, old, Some(old)).await;
    sqlx::query(
        "INSERT INTO budget_entries (group_id, created_by, name, amount_cents, receipt_id)
         VALUES ($1, $2, 'Pain', 120, $3)",
    )
    .bind(group)
    .bind(owner)
    .bind(proof)
    .execute(&db)
    .await
    .unwrap();
    let (unspent, _) = insert_receipt(&db, group, owner, old, Some(now - day * 31)).await;
    let (recent, _) = insert_receipt(&db, group, owner, old, Some(now - day * 29)).await;

    let counts = purge_receipts(&db, &storage, RetentionCutoffs::at(now))
        .await
        .unwrap();

    assert_eq!(
        counts,
        ReceiptPurgeCounts {
            pending: 1,
            unspent: 1
        }
    );
    let mut left = ids(&db, "SELECT id FROM receipts").await;
    left.sort();
    let mut expected = vec![fresh, proof, recent];
    expected.sort();
    assert_eq!(left, expected);
    assert!(!left.contains(&stale) && !left.contains(&unspent));
    let expenses: i64 = sqlx::query_scalar("SELECT count(*) FROM budget_entries")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(expenses, 1);
}

/// The file goes with the row: the stale receipt's object is deleted, the
/// fresh one's stays.
#[sqlx::test]
async fn a_stale_receipt_goes_with_its_file(db: PgPool) {
    let Some((s3, bucket)) = common::real_minio_from_env() else {
        eprintln!(
            "skipping a_stale_receipt_goes_with_its_file: \
             no MINIO_ENDPOINT/ACCESS_KEY/SECRET_KEY/BUCKET in the environment"
        );
        return;
    };
    let storage = manage_our_home::storage::Storage::new(s3.clone(), bucket.clone());
    let now = Utc::now();
    let (group, owner) = receipt_family(&db).await;
    let (_, stale) = insert_receipt(&db, group, owner, now - Duration::hours(25), None).await;
    let (_, fresh) = insert_receipt(&db, group, owner, now - Duration::hours(1), None).await;
    for key in [&stale, &fresh] {
        storage
            .put_object(key, bytes::Bytes::from_static(b"ticket"), "image/jpeg")
            .await
            .unwrap();
    }

    purge_receipts(&db, &storage, RetentionCutoffs::at(now))
        .await
        .unwrap();

    let exists = |key: String| {
        let (s3, bucket) = (s3.clone(), bucket.clone());
        async move {
            s3.head_object()
                .bucket(bucket)
                .key(key)
                .send()
                .await
                .is_ok()
        }
    };
    assert!(!exists(stale).await, "the stale receipt's file");
    assert!(exists(fresh).await, "the fresh receipt's file");
}

/// `receipts` is under a forced RLS policy, as `invitations`: on a role
/// that does not bypass it, the receipts' purge refuses too.
#[sqlx::test]
async fn the_receipts_purge_refuses_a_role_that_does_not_bypass_rls(db: PgPool) {
    let now = Utc::now();
    let (group, owner) = receipt_family(&db).await;
    insert_receipt(&db, group, owner, now - Duration::hours(25), None).await;
    let storage = common::test_state(db.clone()).storage;
    let (role, app_db) = prescribed_role_pool(&db).await;

    let result = purge_receipts(&app_db, &storage, RetentionCutoffs::at(now)).await;
    drop_prescribed_role(&db, app_db, &role).await;

    assert!(result.is_err(), "{result:?}");
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM receipts")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(left, 1);
}

/// `invitations` is under a forced RLS policy: on a role that does not
/// bypass it, its `DELETE` would see no row and the pass would report
/// success. It refuses instead, before deleting anything anywhere.
#[sqlx::test]
async fn the_pass_refuses_a_role_that_does_not_bypass_rls(db: PgPool) {
    let now = Utc::now();
    insert_audit(&db, now - Duration::days(400), "old").await;
    let (role, app_db) = prescribed_role_pool(&db).await;

    let result = purge(&app_db, RetentionCutoffs::at(now)).await;
    drop_prescribed_role(&db, app_db, &role).await;

    assert!(result.is_err(), "{result:?}");
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_log")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(left, 1);
}

/// #908 (user's decision of 2026-11-20): a report on a publication of the
/// shared library is deleted six months after its closure, an open one
/// never. A report whose publication is gone otherwise than by moderation
/// is closed by the pass, as `lapsed`, and its six months start then.
#[sqlx::test]
async fn library_reports_go_six_months_after_their_closure(db: PgPool) {
    let now = Utc::now();
    let six_months = now.checked_sub_months(Months::new(6)).unwrap();
    let minute = Duration::minutes(1);
    let reporter = insert_user(&db, "signalant@example.test", false).await;
    // Verified, or the second pass below would purge the account (#834).
    sqlx::query("UPDATE users SET email_verified = true WHERE id = $1")
        .bind(reporter)
        .execute(&db)
        .await
        .unwrap();
    let live: Uuid = sqlx::query_scalar(
        "WITH l AS (INSERT INTO library_recipes (name) VALUES ('Tarte') RETURNING id),
              p AS (INSERT INTO library_recipe_publishers (library_recipe_id, user_id)
                    SELECT id, $1 FROM l)
         SELECT id FROM l",
    )
    .bind(reporter)
    .fetch_one(&db)
    .await
    .unwrap();

    let old = six_months - Duration::days(9);
    let mut ids = Vec::new();
    for (publication, created, resolution, closed) in [
        // Open, on a live publication, however old: kept open.
        (live, six_months - Duration::days(400), None, None),
        // Open, its publication gone: closed now, kept.
        (Uuid::new_v4(), now - minute, None, None),
        // Closed past six months: deleted.
        (
            Uuid::new_v4(),
            old,
            Some("dismissed"),
            Some(six_months - minute),
        ),
        (
            Uuid::new_v4(),
            old + minute,
            Some("withdrawn"),
            Some(six_months - minute),
        ),
        // Closed a minute short of it: kept.
        (
            Uuid::new_v4(),
            old + minute + minute,
            Some("lapsed"),
            Some(six_months + minute),
        ),
    ] {
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO library_reports
                 (library_recipe_id, reporter_id, reason, created_at, resolution, closed_at)
             VALUES ($1, $2, 'spam', $3, $4, $5) RETURNING id",
        )
        .bind(publication)
        .bind(reporter)
        .bind(created)
        .bind(resolution)
        .bind(closed)
        .fetch_one(&db)
        .await
        .unwrap();
        ids.push(id);
    }

    let counts = purge(&db, RetentionCutoffs::at(now)).await.unwrap();
    assert_eq!(counts.library_reports_lapsed, 1);
    assert_eq!(counts.library_reports, 2);

    let left: Vec<(Uuid, Option<String>, Option<DateTime<Utc>>)> =
        sqlx::query_as("SELECT id, resolution, closed_at FROM library_reports ORDER BY created_at")
            .fetch_all(&db)
            .await
            .unwrap();
    let left_ids: Vec<Uuid> = left.iter().map(|r| r.0).collect();
    assert_eq!(left_ids, vec![ids[0], ids[4], ids[1]]);
    assert_eq!(left[0].1, None);
    assert_eq!(left[2].1.as_deref(), Some("lapsed"));
    // Closed at the pass's clock (`timestamptz` keeps microseconds).
    assert_eq!(
        left[2].2.map(|t| t.timestamp_micros()),
        Some(now.timestamp_micros())
    );

    // Six months on, the lapsed one goes too; the open one stays.
    let later = now.checked_add_months(Months::new(6)).unwrap() + minute;
    let counts = purge(&db, RetentionCutoffs::at(later)).await.unwrap();
    assert_eq!(counts.library_reports_lapsed, 0);
    assert_eq!(counts.library_reports, 2);
    let left: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM library_reports")
        .fetch_all(&db)
        .await
        .unwrap();
    assert_eq!(left, vec![ids[0]]);
}
