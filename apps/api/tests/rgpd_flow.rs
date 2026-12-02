mod common;

use axum::http::{Method, StatusCode};
use common::{
    assert_status, call, drop_prescribed_role, json_body, prescribed_role_pool, set_cookie,
    test_router,
};
use sqlx::PgPool;

async fn register_verify_login(
    router: &axum::Router,
    db: &PgPool,
    email: &str,
    password: &str,
) -> String {
    call(
        router,
        Method::POST,
        "/auth/register",
        None,
        Some(serde_json::json!({"email": email, "password": password, "display_name": email, "declares_minimum_age": true, "accepts_terms": true})),
    )
    .await;
    let token = common::verification_token(db, email).await;
    call(
        router,
        Method::GET,
        &format!("/auth/verify-email?token={token}"),
        None,
        None,
    )
    .await;
    let login = call(
        router,
        Method::POST,
        "/auth/login",
        None,
        Some(serde_json::json!({"email": email, "password": password})),
    )
    .await;
    set_cookie(&login).unwrap()
}

async fn create_group(router: &axum::Router, cookie: &str, name: &str) -> String {
    let res = call(
        router,
        Method::POST,
        "/groups",
        Some(cookie),
        Some(serde_json::json!({"name": name})),
    )
    .await;
    assert_status(&res, StatusCode::CREATED);
    json_body(res).await["id"].as_str().unwrap().to_string()
}

/// The owner invites, the member accepts: returns the invitation token.
async fn join_group(
    router: &axum::Router,
    owner_cookie: &str,
    member_cookie: &str,
    group_id: &str,
) -> String {
    let invite = call(
        router,
        Method::POST,
        &format!("/groups/{group_id}/invitations"),
        Some(owner_cookie),
        Some(serde_json::json!({})),
    )
    .await;
    assert_status(&invite, StatusCode::CREATED);
    let token = json_body(invite).await["token"]
        .as_str()
        .unwrap()
        .to_string();
    let accept = call(
        router,
        Method::POST,
        &format!("/groups/invitations/{token}/accept"),
        Some(member_cookie),
        None,
    )
    .await;
    assert_status(&accept, StatusCode::OK);
    token
}

/// AC: `GET /account/export` returns every category of data the requesting
/// user authored, in the requesting user's own group — and the raw
/// `audit_log` gains an `account_data_exported` entry (architecture.md's
/// RGPD security requirement to audit-log export/deletion actions).
#[sqlx::test]
async fn export_returns_owned_data_across_categories(db: PgPool) {
    let router = test_router(db.clone());
    let cookie =
        register_verify_login(&router, &db, "export-owner@example.test", "owner-password1").await;
    let group_id = create_group(&router, &cookie, "Foyer Export").await;

    // #561: the family's calendar settings, exported with the membership.
    let settings = call(
        &router,
        Method::PATCH,
        &format!("/groups/{group_id}"),
        Some(&cookie),
        Some(serde_json::json!({"school_zone": "B", "alsace_moselle": true})),
    )
    .await;
    assert_status(&settings, StatusCode::OK);

    call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/stock-items"),
        Some(&cookie),
        Some(serde_json::json!({"name": "Farine", "quantity": 2.0, "unit": "kg", "expires_on": "2026-12-01"})),
    )
    .await;

    call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/budget-entries"),
        Some(&cookie),
        Some(serde_json::json!({"name": "Courses", "amount": 12.5})),
    )
    .await;

    let first_message = call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/messages"),
        Some(&cookie),
        Some(serde_json::json!({"content": "Bonjour la famille"})),
    )
    .await;
    let first_message = json_body(first_message).await["id"].clone();
    call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/messages"),
        Some(&cookie),
        Some(serde_json::json!({"content": "Et re-bonjour", "reply_to_id": first_message})),
    )
    .await;

    // #346: registration writes `age_declared_at`, `terms_accepted_at` and
    // `created_at` with the same `now()` of one transaction, so they are equal
    // and an export that handed back one under another's name would still
    // match. Move each to an instant of its own before exporting.
    // #700: the recap's hour is a setting held about the person; moved off
    // its default of 9 so that the export shows the value on file. #853:
    // the agenda and recap switches likewise, off their default of true.
    sqlx::query(
        "UPDATE users SET expiry_digest_hour = 18, expiry_digest_enabled = false,
                          notify_agenda_changed = false
         WHERE email = 'export-owner@example.test'",
    )
    .execute(&db)
    .await
    .unwrap();
    let (declared_at, accepted_at, created_at) = sqlx::query_as::<
        _,
        (
            Option<chrono::DateTime<chrono::Utc>>,
            Option<chrono::DateTime<chrono::Utc>>,
            chrono::DateTime<chrono::Utc>,
        ),
    >(
        "UPDATE users SET age_declared_at = created_at - interval '3 days 7 hours',
                          terms_accepted_at = created_at - interval '1 day 2 hours'
         WHERE email = 'export-owner@example.test'
         RETURNING age_declared_at, terms_accepted_at, created_at",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    let declared_at = declared_at.expect("the declaration was just set");
    let accepted_at = accepted_at.expect("the acceptance was just set");
    assert_ne!(declared_at, created_at);
    assert_ne!(accepted_at, created_at);
    assert_ne!(accepted_at, declared_at);

    let export = call(&router, Method::GET, "/account/export", Some(&cookie), None).await;
    assert_status(&export, StatusCode::OK);
    let doc = json_body(export).await;

    assert_eq!(doc["profile"]["email"], "export-owner@example.test");
    assert_eq!(doc["profile"]["expiry_digest_hour"], 18);
    assert_eq!(doc["profile"]["expiry_digest_enabled"], false);
    assert_eq!(doc["profile"]["notify_agenda_added"], true);
    assert_eq!(doc["profile"]["notify_agenda_changed"], false);
    assert_eq!(doc["profile"]["notify_agenda_deleted"], true);
    // #137, #317: the art. 8 GDPR age declaration is data held about the
    // person, so art. 15 hands it back — the very instant on file, not just a
    // non-null field.
    let exported_at: chrono::DateTime<chrono::Utc> =
        serde_json::from_value(doc["profile"]["age_declared_at"].clone())
            .expect("the export carries the age declaration as a timestamp");
    assert_eq!(exported_at, declared_at);
    // #319: so is the acceptance of the CGU, version and instant on file.
    let terms = sqlx::query!(
        "SELECT terms_accepted_version, terms_accepted_at FROM users
         WHERE email = 'export-owner@example.test'"
    )
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(
        doc["profile"]["terms_accepted_version"],
        terms
            .terms_accepted_version
            .expect("registration records the acceptance")
    );
    let exported_accepted_at: chrono::DateTime<chrono::Utc> =
        serde_json::from_value(doc["profile"]["terms_accepted_at"].clone())
            .expect("the export carries the acceptance as a timestamp");
    assert_eq!(Some(exported_accepted_at), terms.terms_accepted_at);
    assert_eq!(exported_accepted_at, accepted_at);
    assert_eq!(doc["group_memberships"][0]["name"], "Foyer Export");
    assert_eq!(doc["group_memberships"][0]["role"], "owner");
    assert_eq!(doc["group_memberships"][0]["school_zone"], "B");
    assert_eq!(doc["group_memberships"][0]["alsace_moselle"], true);
    assert_eq!(doc["stock_items"][0]["name"], "Farine");
    assert_eq!(doc["stock_items"][0]["expires_on"], "2026-12-01");
    assert_eq!(doc["budget_entries"][0]["name"], "Courses");
    assert_eq!(doc["budget_entries"][0]["amount"], 12.5);
    assert_eq!(doc["messages"][0]["content"], "Bonjour la famille");
    // #464: a reply exports the id of the message it answers.
    assert!(doc["messages"][0]["reply_to_id"].is_null());
    assert_eq!(doc["messages"][1]["content"], "Et re-bonjour");
    assert_eq!(doc["messages"][1]["reply_to_id"], first_message);

    let audit_action: Option<String> = sqlx::query_scalar(
        "SELECT action FROM audit_log WHERE action = 'account_data_exported' LIMIT 1",
    )
    .fetch_optional(&db)
    .await
    .unwrap();
    assert_eq!(audit_action.as_deref(), Some("account_data_exported"));
}

/// AC: export is strictly self-scoped — a second member's content in the
/// same group must never appear in the first member's export.
#[sqlx::test]
async fn export_never_leaks_another_members_content(db: PgPool) {
    let router = test_router(db.clone());
    let owner_cookie =
        register_verify_login(&router, &db, "leak-owner@example.test", "owner-password1").await;
    let group_id = create_group(&router, &owner_cookie, "Foyer Leak").await;

    let invite = call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/invitations"),
        Some(&owner_cookie),
        Some(serde_json::json!({})),
    )
    .await;
    assert_status(&invite, StatusCode::CREATED);
    let token = json_body(invite).await["token"]
        .as_str()
        .unwrap()
        .to_string();

    let member_cookie =
        register_verify_login(&router, &db, "leak-member@example.test", "member-password1").await;
    let accept = call(
        &router,
        Method::POST,
        &format!("/groups/invitations/{token}/accept"),
        Some(&member_cookie),
        None,
    )
    .await;
    assert_status(&accept, StatusCode::OK);

    call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/messages"),
        Some(&owner_cookie),
        Some(serde_json::json!({"content": "Secret du owner"})),
    )
    .await;

    let export = call(
        &router,
        Method::GET,
        "/account/export",
        Some(&member_cookie),
        None,
    )
    .await;
    assert_status(&export, StatusCode::OK);
    let doc = json_body(export).await;
    assert!(doc["messages"].as_array().unwrap().is_empty());
    assert_eq!(doc["group_memberships"][0]["role"], "standard");
}

/// Issue #209, then #140. The export reads the caller's memberships from
/// their own `group_members` rows, not from every group the connection can
/// see — a test pool connects as a superuser, which bypasses RLS. But
/// leaving a group deletes that row and nothing else: what the caller wrote
/// there is still held, so it is still theirs to export (#140). It comes out
/// under `former_groups`, never as a membership, and never with another
/// member's content. The superuser and the `NOBYPASSRLS` role the README
/// prescribes must agree.
#[sqlx::test]
async fn export_covers_the_groups_the_caller_left(db: PgPool) {
    let router = test_router(db.clone());
    let owner_cookie =
        register_verify_login(&router, &db, "scope-owner@example.test", "owner-password1").await;
    let left_group = create_group(&router, &owner_cookie, "Foyer Quitte").await;
    let member_cookie = register_verify_login(
        &router,
        &db,
        "scope-member@example.test",
        "member-password1",
    )
    .await;
    join_group(&router, &owner_cookie, &member_cookie, &left_group).await;
    let own_group = create_group(&router, &member_cookie, "Foyer Garde").await;

    for (group_id, name, cookie) in [
        (&left_group, "Sel", &member_cookie),
        (&own_group, "Riz", &member_cookie),
        (&left_group, "Poivre", &owner_cookie),
    ] {
        let res = call(
            &router,
            Method::POST,
            &format!("/groups/{group_id}/stock-items"),
            Some(cookie),
            Some(serde_json::json!({"name": name, "quantity": 1.0, "unit": "kg"})),
        )
        .await;
        assert_status(&res, StatusCode::CREATED);
    }
    let res = call(
        &router,
        Method::POST,
        &format!("/groups/{left_group}/messages"),
        Some(&member_cookie),
        Some(serde_json::json!({"content": "Écrit avant de partir"})),
    )
    .await;
    assert_status(&res, StatusCode::CREATED);

    let leave = call(
        &router,
        Method::POST,
        &format!("/groups/{left_group}/leave"),
        Some(&member_cookie),
        Some(serde_json::json!({})),
    )
    .await;
    assert_status(&leave, StatusCode::OK);

    let (role, app_db) = prescribed_role_pool(&db).await;
    let scoped_router = test_router(app_db.clone());
    for (label, r) in [("superuser", &router), ("prescribed role", &scoped_router)] {
        let export = call(
            r,
            Method::GET,
            "/account/export",
            Some(&member_cookie),
            None,
        )
        .await;
        assert_status(&export, StatusCode::OK);
        let doc = json_body(export).await;

        let memberships: Vec<&str> = doc["group_memberships"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["group_id"].as_str().unwrap())
            .collect();
        assert_eq!(memberships, [own_group.as_str()], "{label}: memberships");
        assert_eq!(doc["group_memberships"][0]["role"], "owner", "{label}");
        assert_eq!(
            doc["former_groups"],
            serde_json::json!([
                {"group_id": left_group, "name": "Foyer Quitte", "created_by_me": false}
            ]),
            "{label}: former groups"
        );
        let stocks: Vec<(&str, &str)> = doc["stock_items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| (s["group_id"].as_str().unwrap(), s["name"].as_str().unwrap()))
            .collect();
        assert_eq!(
            stocks,
            [(own_group.as_str(), "Riz"), (left_group.as_str(), "Sel")],
            "{label}: stock items — the caller's own, in both groups"
        );
        assert_eq!(
            doc["messages"][0]["content"], "Écrit avant de partir",
            "{label}"
        );
        assert_eq!(
            doc["messages"][0]["group_id"],
            left_group.as_str(),
            "{label}"
        );
    }
    drop(scoped_router);
    drop_prescribed_role(&db, app_db, &role).await;
}

/// Issue #469: a recipe a member selected stays theirs to export after they
/// leave the group. The selection is the only row of the left group that
/// names them, so only the `recipe_selections` branch of
/// `account_export_group_ids()` (0033) can bring the group back into the
/// export. Another member's selection never comes out.
#[sqlx::test]
async fn export_covers_the_recipe_selections_of_a_group_the_caller_left(db: PgPool) {
    let router = test_router(db.clone());
    let owner_cookie =
        register_verify_login(&router, &db, "sel-owner@example.test", "owner-password1").await;
    let group_id = create_group(&router, &owner_cookie, "Foyer Selection").await;
    let member_cookie =
        register_verify_login(&router, &db, "sel-member@example.test", "member-password1").await;
    join_group(&router, &owner_cookie, &member_cookie, &group_id).await;

    let mut recipe_ids = Vec::new();
    for name in ["Gratin", "Soupe"] {
        let res = call(
            &router,
            Method::POST,
            &format!("/groups/{group_id}/recipes"),
            Some(&owner_cookie),
            Some(serde_json::json!({"name": name, "ingredients": []})),
        )
        .await;
        assert_status(&res, StatusCode::CREATED);
        recipe_ids.push(json_body(res).await["id"].as_str().unwrap().to_string());
    }
    for (recipe_id, cookie, body) in [
        (
            &recipe_ids[0],
            &member_cookie,
            serde_json::json!({"servings": 6}),
        ),
        (&recipe_ids[1], &owner_cookie, serde_json::json!({})),
    ] {
        let res = call(
            &router,
            Method::POST,
            &format!("/groups/{group_id}/recipes/{recipe_id}/selection"),
            Some(cookie),
            Some(body),
        )
        .await;
        assert_status(&res, StatusCode::CREATED);
    }

    let leave = call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/leave"),
        Some(&member_cookie),
        Some(serde_json::json!({})),
    )
    .await;
    assert_status(&leave, StatusCode::OK);

    let (role, app_db) = prescribed_role_pool(&db).await;
    let scoped_router = test_router(app_db.clone());
    for (label, r) in [("superuser", &router), ("prescribed role", &scoped_router)] {
        let export = call(
            r,
            Method::GET,
            "/account/export",
            Some(&member_cookie),
            None,
        )
        .await;
        assert_status(&export, StatusCode::OK);
        let doc = json_body(export).await;
        let selections = doc["recipe_selections"].as_array().unwrap();
        assert_eq!(selections.len(), 1, "{label}: {selections:?}");
        assert_eq!(
            selections[0]["recipe_id"],
            recipe_ids[0].as_str(),
            "{label}"
        );
        assert_eq!(selections[0]["group_id"], group_id.as_str(), "{label}");
        assert_eq!(selections[0]["status"], "planned", "{label}");
        assert_eq!(selections[0]["servings"], 6, "{label}");
    }
    drop(scoped_router);
    drop_prescribed_role(&db, app_db, &role).await;
}

/// Issue #140: art. 15 covers everything held that concerns the person, not
/// only what they typed. An event someone else assigned them to, a role
/// someone else gave them, their reminders, attachments, completions, read
/// marker, sessions, invitations, email checks — each has its own category.
/// Bearer secrets stay out: the session id (it is the cookie), the
/// invitation token, the storage key.
#[sqlx::test]
async fn export_covers_what_concerns_the_caller_beyond_what_they_wrote(db: PgPool) {
    let router = test_router(db.clone());
    let owner_cookie =
        register_verify_login(&router, &db, "art15-owner@example.test", "owner-password1").await;
    let group_id = create_group(&router, &owner_cookie, "Foyer Acces").await;
    let member_cookie = register_verify_login(
        &router,
        &db,
        "art15-member@example.test",
        "member-password1",
    )
    .await;
    let token = join_group(&router, &owner_cookie, &member_cookie, &group_id).await;
    let member_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM users WHERE email = 'art15-member@example.test'")
            .fetch_one(&db)
            .await
            .unwrap();

    let role = call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/members/{member_id}/role"),
        Some(&owner_cookie),
        Some(serde_json::json!({"role": "admin"})),
    )
    .await;
    assert_status(&role, StatusCode::OK);

    let create_event = |cookie: String, title: &'static str, assignees: Option<uuid::Uuid>| {
        let router = router.clone();
        let group_id = group_id.clone();
        async move {
            let mut body = serde_json::json!({
                "title": title,
                "starts_at": "2026-10-01T10:00:00Z",
                "ends_at": "2026-10-01T11:00:00Z",
                "is_task": true,
            });
            if let Some(a) = assignees {
                body["assignee_ids"] = serde_json::json!([a]);
            }
            let res = call(
                &router,
                Method::POST,
                &format!("/groups/{group_id}/events"),
                Some(&cookie),
                Some(body),
            )
            .await;
            assert_status(&res, StatusCode::CREATED);
            json_body(res).await["id"].as_str().unwrap().to_string()
        }
    };
    let owners_event =
        create_event(owner_cookie.clone(), "Rendez-vous confie", Some(member_id)).await;
    let members_event = create_event(member_cookie.clone(), "Tache du membre", None).await;

    let reminder = call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/events/{members_event}/reminders"),
        Some(&member_cookie),
        Some(serde_json::json!({"offset_minutes": 30})),
    )
    .await;
    assert_status(&reminder, StatusCode::CREATED);

    // No route to drive for these three without real bytes or a rendered
    // page: the rows are written as the handlers would write them.
    for statement in [
        format!(
            "INSERT INTO event_attachments (event_id, uploaded_by, storage_key, filename, mime_type, size_bytes)
             VALUES ('{members_event}', '{member_id}', 'attachments/export-140-key', 'facture.pdf', 'application/pdf', 1234)"
        ),
        format!(
            "INSERT INTO event_occurrence_completions (event_id, occurrence_at, completed_by)
             VALUES ('{owners_event}', '2026-10-01T10:00:00Z', '{member_id}')"
        ),
        format!(
            "INSERT INTO message_read_state (group_id, user_id) VALUES ('{group_id}', '{member_id}')"
        ),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(statement))
            .execute(&db)
            .await
            .unwrap();
    }

    let (role, app_db) = prescribed_role_pool(&db).await;
    let scoped_router = test_router(app_db.clone());
    for (label, r) in [("superuser", &router), ("prescribed role", &scoped_router)] {
        let export = call(
            r,
            Method::GET,
            "/account/export",
            Some(&member_cookie),
            None,
        )
        .await;
        assert_status(&export, StatusCode::OK);
        let doc = json_body(export).await;
        let text = doc.to_string();

        let titles = |key: &str| -> Vec<String> {
            doc[key]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["title"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(titles("agenda_events"), ["Tache du membre"], "{label}");
        let mut assigned = titles("event_assignments");
        assigned.sort();
        assert_eq!(
            assigned,
            ["Rendez-vous confie", "Tache du membre"],
            "{label}: assigned by someone else, and by default to oneself"
        );

        assert_eq!(doc["event_reminders"][0]["offset_minutes"], 30, "{label}");
        assert_eq!(
            doc["event_reminders"][0]["event_id"],
            members_event.as_str()
        );

        let attachment = &doc["event_attachments"][0];
        assert_eq!(attachment["filename"], "facture.pdf", "{label}");
        assert_eq!(attachment["mime_type"], "application/pdf", "{label}");
        assert_eq!(attachment["size_bytes"], 1234, "{label}");
        let url = attachment["download_url"].as_str().unwrap();
        assert!(
            url.contains("X-Amz-Signature="),
            "{label}: presigned: {url}"
        );
        assert!(
            url.contains("X-Amz-Expires=300"),
            "{label}: short-lived: {url}"
        );
        assert!(attachment.get("storage_key").is_none(), "{label}");

        assert_eq!(
            doc["event_completions"][0]["event_id"],
            owners_event.as_str()
        );
        assert_eq!(doc["message_read_state"][0]["group_id"], group_id.as_str());
        assert!(doc["invitations_sent"].as_array().unwrap().is_empty());
        assert!(!text.contains(&token), "{label}: invitation token exported");

        let sessions = doc["sessions"].as_array().unwrap();
        assert!(!sessions.is_empty(), "{label}");
        // #754: the client each was opened from; a login with no
        // User-Agent is the web's.
        for session in sessions {
            assert_eq!(session["client"], "web", "{label}: {session}");
        }
        let session_id = member_cookie
            .split(';')
            .next()
            .unwrap()
            .split('=')
            .nth(1)
            .unwrap();
        assert!(!text.contains(session_id), "{label}: session id exported");

        assert!(!doc["email_verifications"][0]["consumed_at"].is_null());
        assert!(doc["oauth_identities"].as_array().unwrap().is_empty());
        assert_eq!(doc["profile"]["has_password"], true, "{label}");
        assert_eq!(doc["profile"]["is_superadmin"], false, "{label}");

        let role_change = doc["audit_log"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["action"] == "role_change")
            .expect("the role someone else gave the caller");
        assert_eq!(role_change["by_me"], false, "{label}");
        assert_eq!(role_change["metadata"]["new_role"], "admin", "{label}");
        assert!(role_change.get("actor_user_id").is_none(), "{label}");
    }
    drop(scoped_router);
    drop_prescribed_role(&db, app_db, &role).await;

    // The owner's side: a pending invitation they sent, without its token.
    // (The accepted one is gone: accepting deletes it.)
    let pending = call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/invitations"),
        Some(&owner_cookie),
        Some(serde_json::json!({"invited_email": "art15-invitee@example.test"})),
    )
    .await;
    assert_status(&pending, StatusCode::CREATED);
    let pending_token = json_body(pending).await["token"]
        .as_str()
        .unwrap()
        .to_string();
    let export = call(
        &router,
        Method::GET,
        "/account/export",
        Some(&owner_cookie),
        None,
    )
    .await;
    let doc = json_body(export).await;
    assert_eq!(doc["invitations_sent"][0]["group_id"], group_id.as_str());
    assert_eq!(
        doc["invitations_sent"][0]["invited_email"],
        "art15-invitee@example.test"
    );
    assert_eq!(doc["invitations_sent"].as_array().unwrap().len(), 1);
    assert!(!doc.to_string().contains(&pending_token));
    assert!(doc["event_attachments"].as_array().unwrap().is_empty());
}

/// Front epic F10 prerequisite: `GET /auth/me` reports `has_password` and the
/// pending `deletion_requested_at`, so `apps/web` can decide whether the
/// deletion form must ask for the current password and whether to render the
/// grace-period banner + cancel action instead of the request form. Read live on
/// every request, so requesting/cancelling shows up on the next call with no
/// re-login.
#[sqlx::test]
async fn auth_me_reports_password_and_pending_deletion(db: PgPool) {
    let router = test_router(db.clone());
    let cookie =
        register_verify_login(&router, &db, "me-rgpd@example.test", "owner-password1").await;

    let before = json_body(call(&router, Method::GET, "/auth/me", Some(&cookie), None).await).await;
    assert_eq!(before["has_password"], true);
    assert_eq!(before["deletion_requested_at"], serde_json::Value::Null);

    let delete = call(
        &router,
        Method::POST,
        "/account/delete",
        Some(&cookie),
        Some(serde_json::json!({"current_password": "owner-password1"})),
    )
    .await;
    assert_status(&delete, StatusCode::OK);

    let after = json_body(call(&router, Method::GET, "/auth/me", Some(&cookie), None).await).await;
    assert!(after["deletion_requested_at"].is_string());

    let cancel = call(
        &router,
        Method::POST,
        "/account/delete/cancel",
        Some(&cookie),
        None,
    )
    .await;
    assert_status(&cancel, StatusCode::OK);

    let cancelled =
        json_body(call(&router, Method::GET, "/auth/me", Some(&cookie), None).await).await;
    assert_eq!(cancelled["deletion_requested_at"], serde_json::Value::Null);
}

/// AC: `/account/export` and `/privacy-policy` reject/serve as documented —
/// export requires a session, the privacy policy is public.
#[sqlx::test]
async fn export_requires_auth_and_privacy_policy_is_public(db: PgPool) {
    let router = test_router(db.clone());

    let unauthenticated = call(&router, Method::GET, "/account/export", None, None).await;
    assert_status(&unauthenticated, StatusCode::UNAUTHORIZED);

    let policy = call(&router, Method::GET, "/privacy-policy", None, None).await;
    assert_status(&policy, StatusCode::OK);
}

/// The legal notice (LCEN art. 1-1) and the CGU are public documents, served
/// exactly like the privacy policy: no session, `text/markdown`, non-empty
/// (#132). A visitor must be able to read what they are agreeing to *before*
/// registering, so a session requirement creeping onto these routes has to
/// turn a test red.
#[sqlx::test]
async fn the_legal_notice_and_the_terms_are_public_markdown(db: PgPool) {
    let router = test_router(db.clone());

    for path in ["/legal-notice", "/terms-of-service"] {
        let response = call(&router, Method::GET, path, None, None).await;
        assert_status(&response, StatusCode::OK);
        assert_eq!(
            response
                .headers()
                .get(axum::http::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("text/markdown; charset=utf-8"),
            "{path} is not served as markdown"
        );
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        assert!(
            body.starts_with(b"# "),
            "{path} does not serve the document verbatim"
        );
    }
}

/// #960: the legal notice names the licence the code is actually under
/// (PolyForm Noncommercial 1.0.0 since #914, MIT before), and tells anyone
/// who meets an unlawful content how to report it (LCEN art. 6, DSA art. 16):
/// the « Signaler cette recette » button of a library publication, and the
/// publisher's contact address given under « Éditeur du service ».
#[sqlx::test]
async fn the_legal_notice_names_the_licence_and_how_to_report_a_content(db: PgPool) {
    let router = test_router(db.clone());

    let response = call(&router, Method::GET, "/legal-notice", None, None).await;
    assert_status(&response, StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let notice = std::str::from_utf8(&body).unwrap();

    assert!(
        notice.contains("PolyForm Noncommercial 1.0.0"),
        "the legal notice does not name the PolyForm Noncommercial licence"
    );
    assert!(
        notice.contains("https://polyformproject.org/licenses/noncommercial/1.0.0"),
        "the legal notice does not link to the licence text"
    );
    assert!(
        !notice.contains("MIT"),
        "the legal notice still names the MIT licence"
    );

    let (_, report) = notice
        .split_once("\n## Signaler un contenu illicite\n")
        .expect("the legal notice has no « Signaler un contenu illicite » section");
    let report = report.split("\n## ").next().unwrap();
    assert!(
        report.contains("« Signaler cette recette »"),
        "the report section does not send to the library's report button"
    );
    assert!(
        report.contains("Éditeur du service"),
        "the report section does not send to the publisher's contact address"
    );
}

/// #367: the CGU behind `/terms-of-service` change on a date, not on a
/// deploy, so no cache may reuse them unchecked across that date — the text
/// in force and the announced one alike. Nothing announced, or its date come,
/// `/terms-of-service/announced` is a 404 rather than a stale text.
#[sqlx::test]
async fn the_terms_are_never_reused_from_a_cache(db: PgPool) {
    use manage_our_home_shared::validation::auth::{paris_day, terms_announced_on};
    let router = test_router(db.clone());
    let announced = terms_announced_on(paris_day(chrono::Utc::now()));

    for (path, status) in [
        ("/terms-of-service", StatusCode::OK),
        (
            "/terms-of-service/announced",
            if announced.is_some() {
                StatusCode::OK
            } else {
                StatusCode::NOT_FOUND
            },
        ),
    ] {
        let response = call(&router, Method::GET, path, None, None).await;
        assert_status(&response, status);
        assert_eq!(
            response
                .headers()
                .get(axum::http::header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("no-cache"),
            "{path} may be reused from a cache"
        );
    }
}

/// #992: `/terms-of-service` serves the text of the version in force today,
/// and `/terms-of-service/announced` the one announced after it — each
/// recognised by its own `Version en vigueur` line. Read against the day, so
/// the test holds on either side of the announced date.
#[sqlx::test]
async fn each_terms_route_serves_its_own_version(db: PgPool) {
    use manage_our_home_shared::validation::auth::{
        paris_day, terms_announced_on, terms_in_force_on, TERMS_ANNOUNCED, TERMS_VERSION,
    };
    let router = test_router(db.clone());
    let today = paris_day(chrono::Utc::now());

    let body_of = |response: axum::response::Response| async move {
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        String::from_utf8(body.to_vec()).unwrap()
    };

    let in_force = terms_in_force_on(today);
    assert!(
        in_force == TERMS_VERSION || Some(in_force) == TERMS_ANNOUNCED.map(|a| a.version),
        "the version in force is neither the current nor the announced one"
    );
    let response = call(&router, Method::GET, "/terms-of-service", None, None).await;
    assert_status(&response, StatusCode::OK);
    let text = body_of(response).await;
    assert!(
        text.contains(&format!("\nVersion en vigueur : {in_force}.\n")),
        "/terms-of-service does not serve the version {in_force}"
    );

    let response = call(
        &router,
        Method::GET,
        "/terms-of-service/announced",
        None,
        None,
    )
    .await;
    match terms_announced_on(today) {
        Some(announced) => {
            assert_status(&response, StatusCode::OK);
            let text = body_of(response).await;
            assert!(
                text.contains(&format!("\nVersion en vigueur : {}.\n", announced.version)),
                "/terms-of-service/announced does not serve the version {}",
                announced.version
            );
            assert!(
                announced.version > in_force,
                "the announced version does not come after the one in force"
            );
        }
        None => assert_status(&response, StatusCode::NOT_FOUND),
    }
}

/// Issue #140: a recipe is exported with its ingredients, nested under it.
#[sqlx::test]
async fn export_nests_the_ingredients_under_their_recipe(db: PgPool) {
    let router = test_router(db.clone());
    let cookie =
        register_verify_login(&router, &db, "recipe-owner@example.test", "owner-password1").await;
    let group_id = create_group(&router, &cookie, "Foyer Cuisine").await;
    for (name, ingredients) in [
        (
            "Crepes",
            serde_json::json!([
                {"name": "Lait", "quantity": 0.5, "unit": "l"},
                {"name": "Farine", "quantity": 250.0, "unit": "g", "seasonal_months": [1, 2]},
                {"name": "Sucre", "is_optional": true},
            ]),
        ),
        ("Eau", serde_json::json!([])),
    ] {
        let res = call(
            &router,
            Method::POST,
            &format!("/groups/{group_id}/recipes"),
            Some(&cookie),
            Some(serde_json::json!({
                "name": name,
                "ingredients": ingredients,
                // #405: the page an imported recipe came from.
                "source_url": (name == "Crepes").then_some("https://www.marmiton.org/recettes/crepes.aspx"),
                // #470: the number of people it is written for.
                "servings": (name == "Crepes").then_some(4),
                // #539: how long it takes, in minutes.
                "duration_minutes": (name == "Crepes").then_some(30),
            })),
        )
        .await;
        assert_status(&res, StatusCode::CREATED);
    }
    // #822: the Crepes cooked, with the opinion and its note kept with the meal.
    let crepes_id: uuid::Uuid = sqlx::query_scalar("SELECT id FROM recipes WHERE name = 'Crepes'")
        .fetch_one(&db)
        .await
        .unwrap();
    for (path, body) in [
        ("selection", serde_json::json!({"servings": 4})),
        (
            "selection/done",
            serde_json::json!({"removals": [], "taste": "aime", "taste_note": "Trop long un soir de semaine."}),
        ),
    ] {
        let res = call(
            &router,
            Method::POST,
            &format!("/groups/{group_id}/recipes/{crepes_id}/{path}"),
            Some(&cookie),
            Some(body),
        )
        .await;
        assert!(res.status().is_success(), "{path}: {}", res.status());
    }

    let export = call(&router, Method::GET, "/account/export", Some(&cookie), None).await;
    assert_status(&export, StatusCode::OK);
    let doc = json_body(export).await;
    let meals = doc["meal_history"].as_array().unwrap();
    assert_eq!(meals.len(), 1);
    assert_eq!(meals[0]["taste"], "aime");
    assert_eq!(meals[0]["taste_note"], "Trop long un soir de semaine.");
    let recipes = doc["recipes"].as_array().unwrap();
    let crepes = recipes.iter().find(|r| r["name"] == "Crepes").unwrap();
    assert_eq!(
        crepes["ingredients"],
        serde_json::json!([
            {"name": "Farine", "quantity": 250.0, "unit": "g", "is_optional": false, "seasonal_months": [1, 2]},
            {"name": "Lait", "quantity": 0.5, "unit": "l", "is_optional": false, "seasonal_months": null},
            {"name": "Sucre", "quantity": null, "unit": null, "is_optional": true, "seasonal_months": null},
        ])
    );
    assert_eq!(
        crepes["source_url"],
        "https://www.marmiton.org/recettes/crepes.aspx"
    );
    let eau = recipes.iter().find(|r| r["name"] == "Eau").unwrap();
    assert_eq!(eau["ingredients"], serde_json::json!([]));
    assert_eq!(eau["source_url"], serde_json::Value::Null);
    assert_eq!(crepes["servings"], 4);
    assert_eq!(eau["servings"], serde_json::Value::Null);
    assert_eq!(crepes["duration_minutes"], 30);
    assert_eq!(eau["duration_minutes"], serde_json::Value::Null);

    let held: i64 = sqlx::query_scalar("SELECT count(*) FROM recipe_ingredients")
        .fetch_one(&db)
        .await
        .unwrap();
    let exported: usize = recipes
        .iter()
        .map(|r| r["ingredients"].as_array().unwrap().len())
        .sum();
    assert_eq!(exported as i64, held, "every ingredient held is exported");
}

/// Issue #905: the recipes the caller published to the shared library come
/// out of their export, each with its ingredients in their order and the
/// recipe it was taken from; another user's publication does not.
#[sqlx::test]
async fn export_lists_the_callers_library_publications(db: PgPool) {
    let router = test_router(db.clone());
    let cookie =
        register_verify_login(&router, &db, "publisher@example.test", "owner-password1").await;
    register_verify_login(&router, &db, "other-pub@example.test", "owner-password1").await;
    let group_id = create_group(&router, &cookie, "Foyer Bibliotheque").await;
    let res = call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/recipes"),
        Some(&cookie),
        Some(serde_json::json!({"name": "Tarte", "ingredients": []})),
    )
    .await;
    assert_status(&res, StatusCode::CREATED);
    let recipe = json_body(res).await["id"].as_str().unwrap().to_string();

    for (email, name, source) in [
        (
            "publisher@example.test",
            "Tarte aux poireaux",
            Some(recipe.clone()),
        ),
        ("other-pub@example.test", "Soupe", None),
    ] {
        sqlx::query(
            "WITH l AS (
                 INSERT INTO library_recipes (name, instructions, servings, duration_minutes)
                 VALUES ($2, 'Cuire.', 4, 45) RETURNING id
             ), p AS (
                 INSERT INTO library_recipe_publishers (library_recipe_id, user_id, source_recipe_id)
                 SELECT l.id, u.id, $3::uuid FROM l, users u WHERE u.email = $1
             )
             INSERT INTO library_ingredients (library_recipe_id, position, name, quantity, unit,
                                              seasonal_months)
             SELECT id, 1, 'Pâte brisée', 1, NULL, NULL::int[] FROM l
             UNION ALL SELECT id, 0, 'Poireau', 3, 'pièce', '{10,11}'::int[] FROM l",
        )
        .bind(email)
        .bind(name)
        .bind(source.map(|s| uuid::Uuid::parse_str(&s).unwrap()))
        .execute(&db)
        .await
        .unwrap();
    }

    let export = call(&router, Method::GET, "/account/export", Some(&cookie), None).await;
    assert_status(&export, StatusCode::OK);
    let doc = json_body(export).await;
    let published = doc["library_recipes"].as_array().unwrap();
    assert_eq!(published.len(), 1, "{published:?}");
    let tarte = &published[0];
    assert_eq!(tarte["name"], "Tarte aux poireaux");
    assert_eq!(tarte["instructions"], "Cuire.");
    assert_eq!(tarte["servings"], 4);
    assert_eq!(tarte["duration_minutes"], 45);
    assert_eq!(tarte["source_recipe_id"], recipe.as_str());
    assert!(tarte["id"].is_string() && tarte["published_at"].is_string());
    assert_eq!(
        tarte["ingredients"],
        serde_json::json!([
            {"name": "Poireau", "quantity": 3.0, "unit": "pièce", "is_optional": false, "seasonal_months": [10, 11]},
            {"name": "Pâte brisée", "quantity": 1.0, "unit": null, "is_optional": false, "seasonal_months": null},
        ])
    );
}

/// Issue #140: an invitation another member sent to the caller's address is
/// data about them, even from a group they never joined. It comes out with
/// its group and its sender, as the invitation email states them — not its
/// token, not the group as a former membership, nothing else of the group.
/// Addresses compare whatever their capitals, as registration and login
/// compare them (#459): an invitation to `Invitee@Example.test` is one to
/// `invitee@example.test`, stored as such.
#[sqlx::test]
async fn export_lists_the_invitations_addressed_to_the_caller(db: PgPool) {
    let router = test_router(db.clone());
    let owner_cookie =
        register_verify_login(&router, &db, "inviter@example.test", "owner-password1").await;
    let group_id = create_group(&router, &owner_cookie, "Foyer Invitant").await;
    let invitee_cookie =
        register_verify_login(&router, &db, "invitee@example.test", "member-password1").await;

    let mut tokens = Vec::new();
    for email in [
        "invitee@example.test",
        "Invitee@Example.test",
        "someone-else@example.test",
    ] {
        let res = call(
            &router,
            Method::POST,
            &format!("/groups/{group_id}/invitations"),
            Some(&owner_cookie),
            Some(serde_json::json!({"invited_email": email})),
        )
        .await;
        assert_status(&res, StatusCode::CREATED);
        tokens.push(json_body(res).await["token"].as_str().unwrap().to_string());
    }
    let res = call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/stock-items"),
        Some(&owner_cookie),
        Some(serde_json::json!({"name": "Contenu du groupe", "quantity": 1.0, "unit": "kg"})),
    )
    .await;
    assert_status(&res, StatusCode::CREATED);

    let (role, app_db) = prescribed_role_pool(&db).await;
    let scoped_router = test_router(app_db.clone());
    for (label, r) in [("superuser", &router), ("prescribed role", &scoped_router)] {
        let export = call(
            r,
            Method::GET,
            "/account/export",
            Some(&invitee_cookie),
            None,
        )
        .await;
        assert_status(&export, StatusCode::OK);
        let doc = json_body(export).await;
        let received = doc["invitations_received"].as_array().unwrap();
        assert_eq!(
            received.len(),
            2,
            "{label}: the two to my address, whatever its capitals"
        );
        for invitation in received {
            assert_eq!(invitation["group_id"], group_id.as_str(), "{label}");
            assert_eq!(invitation["group_name"], "Foyer Invitant", "{label}");
            assert_eq!(invitation["invited_by"], "inviter@example.test", "{label}");
            assert_eq!(
                invitation["invited_email"], "invitee@example.test",
                "{label}"
            );
            assert!(invitation.get("token").is_none(), "{label}");
        }

        let text = doc.to_string();
        for token in &tokens {
            assert!(!text.contains(token.as_str()), "{label}: token exported");
        }
        assert!(
            !text.contains("Contenu du groupe"),
            "{label}: group content"
        );
        assert!(
            !text.contains("someone-else"),
            "{label}: another invitation"
        );
        assert!(
            doc["former_groups"].as_array().unwrap().is_empty(),
            "{label}"
        );
        assert!(
            doc["group_memberships"].as_array().unwrap().is_empty(),
            "{label}"
        );
    }
    drop(scoped_router);
    drop_prescribed_role(&db, app_db, &role).await;
}

/// A credentials provider that always fails, as a storage whose secret
/// cannot be loaded would. (A client with no provider at all does not fail:
/// it hands out an unsigned URL.)
#[derive(Debug)]
struct NoCredentials;

impl aws_credential_types::provider::ProvideCredentials for NoCredentials {
    fn provide_credentials<'a>(
        &'a self,
    ) -> aws_credential_types::provider::future::ProvideCredentials<'a>
    where
        Self: 'a,
    {
        aws_credential_types::provider::future::ProvideCredentials::ready(Err(
            aws_credential_types::provider::error::CredentialsError::not_loaded("test: none"),
        ))
    }
}

/// Issue #140: an attachment whose link cannot be signed keeps its metadata,
/// with a `null` link, and does not take the rest of the export down.
#[sqlx::test]
async fn an_attachment_that_cannot_be_signed_keeps_its_metadata(db: PgPool) {
    let unsigned = aws_sdk_s3::Client::from_conf(
        aws_sdk_s3::config::Builder::new()
            .behavior_version(aws_sdk_s3::config::BehaviorVersion::latest())
            .region(aws_sdk_s3::config::Region::new("us-east-1"))
            .endpoint_url("http://127.0.0.1:1")
            .credentials_provider(NoCredentials)
            .force_path_style(true)
            .build(),
    );
    let router = common::test_router_with_storage(
        db.clone(),
        manage_our_home::storage::Storage::new(unsigned, "manage-our-home".into()),
    );
    let cookie =
        register_verify_login(&router, &db, "unsigned@example.test", "owner-password1").await;
    let group_id = create_group(&router, &cookie, "Foyer Sans Signature").await;
    let res = call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/events"),
        Some(&cookie),
        Some(serde_json::json!({
            "title": "Avec piece jointe",
            "starts_at": "2026-10-01T10:00:00Z",
            "ends_at": "2026-10-01T11:00:00Z",
        })),
    )
    .await;
    assert_status(&res, StatusCode::CREATED);
    let event_id = json_body(res).await["id"].as_str().unwrap().to_string();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO event_attachments (event_id, uploaded_by, storage_key, filename, mime_type, size_bytes)
         SELECT '{event_id}', id, 'attachments/unsigned-140', 'scan.png', 'image/png', 42
         FROM users WHERE email = 'unsigned@example.test'"
    )))
    .execute(&db)
    .await
    .unwrap();

    let export = call(&router, Method::GET, "/account/export", Some(&cookie), None).await;
    assert_status(&export, StatusCode::OK);
    let doc = json_body(export).await;
    let attachment = &doc["event_attachments"][0];
    assert_eq!(attachment["filename"], "scan.png");
    assert_eq!(attachment["size_bytes"], 42);
    assert!(attachment["download_url"].is_null(), "{attachment}");
    assert_eq!(doc["agenda_events"][0]["title"], "Avec piece jointe");
}

/// Issue #140: every table of the schema is accounted for — exported under a
/// key of the document, or left out for a stated reason. A table added
/// without deciding which fails here.
#[sqlx::test]
async fn export_accounts_for_every_table(db: PgPool) {
    const EXPORTED: &[(&str, &str)] = &[
        ("users", "profile"),
        ("groups", "group_memberships / former_groups"),
        ("group_members", "group_memberships"),
        ("events", "agenda_events / event_assignments"),
        ("event_assignees", "event_assignments"),
        ("event_reminders", "event_reminders"),
        ("scheduled_notifications", "reminder_notifications"),
        ("event_attachments", "event_attachments"),
        ("event_occurrence_completions", "event_completions"),
        ("stock_items", "stock_items"),
        ("recipes", "recipes"),
        ("recipe_ingredients", "recipes"),
        ("meal_history", "meal_history"),
        ("recipe_selections", "recipe_selections"),
        ("grocery_items", "grocery_items"),
        ("budget_entries", "budget_entries"),
        ("budget_entry_grocery_items", "budget_entries"),
        ("budget_categories", "budget_settings"),
        ("budget_settings", "budget_settings"),
        ("messages", "messages"),
        ("message_read_state", "message_read_state"),
        ("calendar_imports", "calendar_imports"),
        ("invitations", "invitations_sent / invitations_received"),
        ("sessions", "sessions"),
        ("oauth_identities", "oauth_identities"),
        ("email_verification_tokens", "email_verifications"),
        ("password_reset_tokens", "password_resets"),
        ("audit_log", "audit_log"),
        ("push_subscriptions", "push_subscriptions"),
        ("notifications", "notifications"),
        ("user_allergies", "allergies"),
        ("allergy_sharing", "allergies"),
        ("user_dislikes", "dislikes"),
        ("library_recipes", "library_recipes"),
        ("library_ingredients", "library_recipes"),
        ("library_recipe_publishers", "library_recipes"),
        ("library_reports", "library_reports"),
        ("receipts", "receipts"),
    ];
    const LEFT_OUT: &[(&str, &str)] = &[
        (
            "library_withdrawn_sources",
            "the family recipes whose publication the superadmin withdrew (#908): a recipe, \
             no account; the family's content, not the person's",
        ),
        (
            "account_reactivation_requests",
            "exists only while the account is deactivated, when AuthUser refuses the export",
        ),
        (
            "calendar_import_events",
            "sync bookkeeping (feed UID -> event); the events are exported themselves",
        ),
        ("_sqlx_migrations", "schema history, no personal data"),
        (
            "login_throttle",
            "the login lock's counters (#427): HMAC pseudonyms of (address, typed email), \
             not tied to an account, which the export could only find by recomputing them; \
             never exported while they lived in memory, and not now",
        ),
        (
            "rate_limit_log",
            "the recipe import's per-member counter and the Open Food Facts one (#428): HMAC \
             pseudonyms and admission times, never exported while they lived in memory; and \
             the account-exists notice's per-address counter (#570): the times the notice \
             was mailed to an address, under a pseudonym the server can recompute from \
             users.email, not exported either (its place in the register: #573); and the \
             native Google sign-in's per-address counter (#669), client addresses not tied \
             to an account; every row purged within the hour after its last admission \
             leaves its window",
        ),
        (
            "google_sign_in_nonces",
            "the native Google sign-in's nonces (#669): the SHA-256 of a random value and \
             its expiry, tied to no account; deleted when spent, and once past its five \
             minutes by the next nonce issued",
        ),
        (
            "csp_report_throttle",
            "the CSP report counter (#428): HMAC pseudonyms of client addresses, not tied \
             to an account",
        ),
        (
            "budget_alerts",
            "the budget alerts already sent (#536): a family, a month, a category and a \
             threshold, no account; the notifications they wrote are exported to their \
             recipients",
        ),
        (
            "stock_expiry_announcements",
            "the expiry recap's bookkeeping (#700): which family item a recap announced to the \
             account, for which date; the recaps themselves are exported to their recipient \
             (notifications), the items with the family's stock",
        ),
        (
            "group_equipment",
            "the household's kitchen equipment (#817): equipment codes of a family, no account",
        ),
        (
            "group_access_policies",
            "a family's access policy (#863): the lowest role admitted to each restricted \
             feature, a family's setting, no account",
        ),
        (
            "ingredient_links",
            "a family's links from an article's name to an ingredient category (#903): \
             family content, no personal data; who set a link is a current member only, \
             and the link goes with the membership (0064)",
        ),
        (
            "off_products",
            "Open Food Facts' public product records, keyed by code: no family, no account",
        ),
        (
            "school_holidays",
            "the national school calendar's periods (#563), keyed by zone: no family, no account",
        ),
    ];

    let mut tables: Vec<String> = sqlx::query_scalar(
        "SELECT table_name::text FROM information_schema.tables
         WHERE table_schema = 'public' AND table_type = 'BASE TABLE'",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    tables.sort();
    let mut accounted: Vec<String> = EXPORTED
        .iter()
        .chain(LEFT_OUT)
        .map(|(t, _)| t.to_string())
        .collect();
    accounted.sort();
    assert_eq!(tables, accounted);

    // And each key named above is really in the document.
    let router = test_router(db.clone());
    let cookie =
        register_verify_login(&router, &db, "tables@example.test", "owner-password1").await;
    let export = call(&router, Method::GET, "/account/export", Some(&cookie), None).await;
    let doc = json_body(export).await;
    for (table, keys) in EXPORTED {
        for key in keys.split(" / ") {
            assert!(doc.get(key).is_some(), "{table}: no `{key}` in the export");
        }
    }
}

/// Issue #299: the same bookkeeping, one level down. The table-level guard
/// above passes as soon as a table is listed, so a new column referencing
/// `users(id)` in a table it already covers would slip through it — and
/// through `account_export_group_ids()` (0019), which lists its columns by
/// hand. Every such column is accounted for here: read by the export, or
/// left out for a stated reason. A column added without deciding which
/// fails here.
#[sqlx::test]
async fn export_accounts_for_every_column_referencing_users(db: PgPool) {
    // Family-scoped columns: `account_export_group_ids()` (0019) must name
    // each of them, or the rows a person wrote in a group they have left
    // drop out of the export. Adding one here means adding it there, in a
    // new migration.
    const FAMILY_SCOPED: &[(&str, &str)] = &[
        ("groups", "created_by"),
        ("group_members", "user_id"),
        ("events", "created_by"),
        ("event_assignees", "user_id"),
        ("event_attachments", "uploaded_by"),
        ("event_occurrence_completions", "completed_by"),
        ("stock_items", "created_by"),
        ("recipes", "created_by"),
        ("meal_history", "created_by"),
        ("recipe_selections", "created_by"),
        ("grocery_items", "created_by"),
        ("budget_entries", "created_by"),
        ("messages", "created_by"),
        ("message_read_state", "user_id"),
        ("calendar_imports", "created_by"),
        ("invitations", "created_by"),
        ("receipts", "uploaded_by"),
    ];
    // Account-scoped columns: read directly on the user's id, no group.
    const ACCOUNT_SCOPED: &[(&str, &str)] = &[
        ("sessions", "user_id"),
        ("oauth_identities", "user_id"),
        ("email_verification_tokens", "user_id"),
        ("password_reset_tokens", "user_id"),
        ("audit_log", "actor_user_id"),
        ("push_subscriptions", "user_id"),
        ("notifications", "user_id"),
        // #817: the member's own food constraints, under `app.user_id`.
        ("user_allergies", "user_id"),
        ("user_dislikes", "user_id"),
        // Its key is onto the membership (`group_members`), which deletes
        // it when the membership ends; read with the allergies.
        ("allergy_sharing", "user_id"),
        // #905: who published what to the shared library, under
        // `app.user_id`; read with the publications.
        ("library_recipe_publishers", "user_id"),
        // #908: the reports the person made, under `app.user_id`.
        ("library_reports", "reporter_id"),
    ];
    const LEFT_OUT: &[(&str, &str, &str)] = &[
        (
            "account_reactivation_requests",
            "user_id",
            "exists only while the account is deactivated, when AuthUser refuses the export",
        ),
        // The comment of 0019 says its list follows "every column that
        // references users(id)"; this one is not in it, and need not be.
        (
            "invitations",
            "consumed_by",
            "never written: accepting an invitation deletes the row",
        ),
        // #534: the account whose action caused a notification addressed to
        // another member. The row is the recipient's, exported to them; the
        // account purge deletes it with the actor (its text may name them).
        (
            "notifications",
            "actor_id",
            "names who caused another member's notification, exported to its recipient",
        ),
        // #638: who paid an expense. Its key is onto the membership, not
        // onto `users`, and drops to NULL when the membership ends (0039):
        // the family is already among the person's through
        // `group_members.user_id`. The export reads it with the entries.
        (
            "budget_entries",
            "paid_by",
            "names a current member only, whose family group_members already lists",
        ),
        // #700: the recap's bookkeeping, deleted with the account's purge.
        (
            "stock_expiry_announcements",
            "user_id",
            "which item a recap announced to the account; the recaps are exported",
        ),
        // #903: who set an ingredient link. Its key is onto the membership
        // and cascades when it ends (0064): a current member only.
        (
            "ingredient_links",
            "created_by",
            "who set a family's ingredient link; deleted with the membership",
        ),
    ];

    // A key onto `group_members` names a person too, through its
    // `user_id` (#638): its column on that side counts as one onto `users`.
    let mut columns: Vec<String> = sqlx::query_scalar(
        "SELECT c.conrelid::regclass::text || '.' || a.attname::text
         FROM pg_constraint c
         CROSS JOIN LATERAL unnest(c.conkey, c.confkey) AS k(attnum, fattnum)
         JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = k.attnum
         JOIN pg_attribute f ON f.attrelid = c.confrelid AND f.attnum = k.fattnum
         WHERE c.contype = 'f'
           AND (c.confrelid = 'public.users'::regclass
                OR (c.confrelid = 'public.group_members'::regclass
                    AND f.attname = 'user_id'))",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    columns.sort();
    let mut accounted: Vec<String> = FAMILY_SCOPED
        .iter()
        .chain(ACCOUNT_SCOPED)
        .copied()
        .chain(LEFT_OUT.iter().map(|(t, c, _)| (*t, *c)))
        .map(|(t, c)| format!("{t}.{c}"))
        .collect();
    accounted.sort();
    assert_eq!(columns, accounted);

    // And each family-scoped column is matched against the caller in the
    // function itself, branch by branch. Each `UNION` branch reads
    // `FROM|JOIN <table> <alias>` and compares `<alias>.<column> = me.id`;
    // a column passes only if one branch does both for it, so a removed
    // branch, or one that keeps its table but compares another column,
    // fails here even when other branches join the same table or compare a
    // column of the same name. The check reads the text, SQL comments
    // included: a branch commented out with `--` still satisfies it. Nor
    // does it prove that the branch returns the right group id, or that no
    // extra condition empties it.
    let definition: String =
        sqlx::query_scalar("SELECT pg_get_functiondef('account_export_group_ids()'::regprocedure)")
            .fetch_one(&db)
            .await
            .unwrap();
    let branches: Vec<Vec<&str>> = definition
        .split("UNION")
        .map(|branch| {
            branch
                .split_whitespace()
                .map(|token| token.trim_end_matches(','))
                .collect()
        })
        .collect();
    for (table, column) in FAMILY_SCOPED {
        let matched = branches.iter().any(|tokens| {
            tokens.windows(3).any(|read| {
                matches!(read[0], "FROM" | "JOIN") && read[1] == *table && {
                    let compared = format!("{}.{column}", read[2]);
                    tokens
                        .windows(3)
                        .any(|cmp| cmp[0] == compared && cmp[1] == "=" && cmp[2] == "me.id")
                }
            })
        });
        assert!(
            matched,
            "no branch of account_export_group_ids() reads {table} and matches its {column} on the caller"
        );
    }
}

/// Issue #140: the two functions of 0019 look across families, so PUBLIC
/// cannot run them; a role holding only table grants is refused.
#[sqlx::test]
async fn the_export_functions_are_not_executable_by_public(db: PgPool) {
    let role = format!("no_exec_{}", uuid::Uuid::new_v4().simple());
    for statement in [
        format!("CREATE ROLE {role} NOSUPERUSER NOBYPASSRLS"),
        format!("GRANT SELECT ON ALL TABLES IN SCHEMA public TO {role}"),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(statement))
            .execute(&db)
            .await
            .unwrap();
    }
    for function in [
        "account_export_group_ids()",
        "account_export_received_invitations()",
    ] {
        let mut tx = manage_our_home::db::begin(&db).await.unwrap();
        sqlx::query(sqlx::AssertSqlSafe(format!("SET LOCAL ROLE {role}")))
            .execute(&mut *tx)
            .await
            .unwrap();
        let err = sqlx::query(sqlx::AssertSqlSafe(format!("SELECT * FROM {function}")))
            .execute(&mut *tx)
            .await
            .unwrap_err();
        assert!(
            err.to_string().contains("permission denied"),
            "{function}: {err}"
        );
        tx.rollback().await.unwrap();
    }
    for statement in [format!("DROP OWNED BY {role}"), format!("DROP ROLE {role}")] {
        sqlx::query(sqlx::AssertSqlSafe(statement))
            .execute(&db)
            .await
            .unwrap();
    }
}

/// Issue #140: the two functions of 0019 run with their owner's rights, so
/// they must not resolve a name to an object the caller created. A caller
/// may create TEMP objects, and `pg_temp` is searched first unless the
/// function's `search_path` names it last. Here the runtime role shadows
/// `users` with a TEMP VIEW that gives every account the address of an
/// invitation sent to someone with no account at all: the function must
/// keep reading the real `users` and return nothing.
#[sqlx::test]
async fn a_temp_object_of_the_caller_cannot_shadow_the_export_functions_tables(db: PgPool) {
    let router = test_router(db.clone());
    let owner_cookie =
        register_verify_login(&router, &db, "shadow-owner@example.test", "owner-password1").await;
    let group_id = create_group(&router, &owner_cookie, "Foyer Ombre").await;
    let res = call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/invitations"),
        Some(&owner_cookie),
        Some(serde_json::json!({"invited_email": "no-account@example.test"})),
    )
    .await;
    assert_status(&res, StatusCode::CREATED);
    let caller_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM users WHERE email = 'shadow-owner@example.test'")
            .fetch_one(&db)
            .await
            .unwrap();

    let (role, app_db) = prescribed_role_pool(&db).await;
    let mut conn = app_db.acquire().await.unwrap();
    sqlx::query(
        "CREATE TEMP VIEW users AS
         SELECT id, 'no-account@example.test'::text AS email, display_name FROM public.users",
    )
    .execute(&mut *conn)
    .await
    .unwrap();
    sqlx::query("SELECT set_config('app.user_id', $1, false)")
        .bind(caller_id.to_string())
        .execute(&mut *conn)
        .await
        .unwrap();
    // The view is live for this session: unqualified, `users` is the fake.
    let shadowed: String = sqlx::query_scalar("SELECT email FROM users WHERE id = $1")
        .bind(caller_id)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(shadowed, "no-account@example.test");

    let leaked: i64 =
        sqlx::query_scalar("SELECT count(*) FROM account_export_received_invitations()")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(leaked, 0, "an invitation to another address came out");
    let groups: Vec<uuid::Uuid> = sqlx::query_scalar("SELECT * FROM account_export_group_ids()")
        .fetch_all(&mut *conn)
        .await
        .unwrap();
    assert_eq!(groups, [uuid::Uuid::parse_str(&group_id).unwrap()]);

    drop(conn);
    drop_prescribed_role(&db, app_db, &role).await;
}

/// Issue #620: an event's privacy is part of what the export says about it,
/// in both categories that carry events — the ones the caller created and
/// the ones they are assigned to. Read through the prescribed role, under
/// which a private event is visible to its participants alone: the caller
/// is one of each, and finds both.
#[sqlx::test]
async fn export_states_whether_each_event_is_private(db: PgPool) {
    let router = test_router(db.clone());
    let owner_cookie =
        register_verify_login(&router, &db, "p620-owner@example.test", "owner-password1").await;
    let group_id = create_group(&router, &owner_cookie, "Foyer Prive").await;
    let member_cookie =
        register_verify_login(&router, &db, "p620-member@example.test", "member-password1").await;
    join_group(&router, &owner_cookie, &member_cookie, &group_id).await;
    let member_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM users WHERE email = 'p620-member@example.test'")
            .fetch_one(&db)
            .await
            .unwrap();

    for (cookie, title, is_private, assignee) in [
        (&member_cookie, "Mien partage", false, None),
        (&member_cookie, "Mien prive", true, None),
        (&owner_cookie, "Confie prive", true, Some(member_id)),
    ] {
        let mut body = serde_json::json!({
            "title": title,
            "starts_at": "2026-10-01T10:00:00Z",
            "ends_at": "2026-10-01T11:00:00Z",
            "is_task": true,
            "is_private": is_private,
        });
        if let Some(a) = assignee {
            body["assignee_ids"] = serde_json::json!([a]);
        }
        let res = call(
            &router,
            Method::POST,
            &format!("/groups/{group_id}/events"),
            Some(cookie),
            Some(body),
        )
        .await;
        assert_status(&res, StatusCode::CREATED);
    }

    let (role, app_db) = prescribed_role_pool(&db).await;
    let scoped_router = test_router(app_db.clone());
    let export = call(
        &scoped_router,
        Method::GET,
        "/account/export",
        Some(&member_cookie),
        None,
    )
    .await;
    assert_status(&export, StatusCode::OK);
    let doc = json_body(export).await;
    let privacy = |key: &str| -> Vec<(String, bool)> {
        let mut rows: Vec<(String, bool)> = doc[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                (
                    e["title"].as_str().unwrap().to_string(),
                    e["is_private"].as_bool().expect("is_private is a boolean"),
                )
            })
            .collect();
        rows.sort();
        rows
    };
    assert_eq!(
        privacy("agenda_events"),
        [
            ("Mien partage".to_string(), false),
            ("Mien prive".to_string(), true)
        ]
    );
    assert_eq!(
        privacy("event_assignments"),
        [
            ("Confie prive".to_string(), true),
            ("Mien partage".to_string(), false),
            ("Mien prive".to_string(), true),
        ]
    );

    drop(scoped_router);
    drop_prescribed_role(&db, app_db, &role).await;
}

/// Issue #620 (review of the PR): what a person put on an event stays theirs
/// to export after they stop being a participant of it. Read through the
/// prescribed role, a private event they were removed from is invisible, and
/// so would be the attachment and the completion they left on it — rows that
/// still name them (art. 15).
#[sqlx::test]
async fn export_keeps_own_rows_on_a_private_event_the_caller_cannot_see(db: PgPool) {
    let router = test_router(db.clone());
    let owner_cookie = register_verify_login(
        &router,
        &db,
        "p620-former-owner@example.test",
        "owner-password1",
    )
    .await;
    let group_id = create_group(&router, &owner_cookie, "Foyer Ancien").await;
    let member_cookie = register_verify_login(
        &router,
        &db,
        "p620-former-member@example.test",
        "member-password1",
    )
    .await;
    join_group(&router, &owner_cookie, &member_cookie, &group_id).await;
    let member_id: uuid::Uuid =
        sqlx::query_scalar("SELECT id FROM users WHERE email = 'p620-former-member@example.test'")
            .fetch_one(&db)
            .await
            .unwrap();

    // A private event of the owner's, which the member was never part of:
    // the rows below are written straight in the database, as they would be
    // left by a participant since removed from the "pour qui".
    let res = call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/events"),
        Some(&owner_cookie),
        Some(serde_json::json!({
            "title": "Cache au membre",
            "starts_at": "2026-10-01T10:00:00Z",
            "ends_at": "2026-10-01T11:00:00Z",
            "is_task": true,
            "is_private": true,
        })),
    )
    .await;
    assert_status(&res, StatusCode::CREATED);
    let event_id = json_body(res).await["id"].as_str().unwrap().to_string();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO event_attachments (event_id, uploaded_by, storage_key, filename, mime_type, size_bytes)
         VALUES ('{event_id}', '{member_id}', 'attachments/former-620', 'reste.pdf', 'application/pdf', 7)"
    )))
    .execute(&db)
    .await
    .unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO event_occurrence_completions (event_id, occurrence_at, completed_by)
         VALUES ('{event_id}', '2026-10-01T10:00:00Z', '{member_id}')"
    )))
    .execute(&db)
    .await
    .unwrap();

    let (role, app_db) = prescribed_role_pool(&db).await;
    let scoped_router = test_router(app_db.clone());
    let export = call(
        &scoped_router,
        Method::GET,
        "/account/export",
        Some(&member_cookie),
        None,
    )
    .await;
    assert_status(&export, StatusCode::OK);
    let doc = json_body(export).await;
    assert_eq!(doc["event_attachments"].as_array().unwrap().len(), 1);
    assert_eq!(doc["event_attachments"][0]["filename"], "reste.pdf");
    assert_eq!(doc["event_completions"].as_array().unwrap().len(), 1);
    // Nothing of the event itself leaks: the member is not a participant.
    assert!(doc["agenda_events"].as_array().unwrap().is_empty());
    assert!(doc["event_assignments"].as_array().unwrap().is_empty());

    drop(scoped_router);
    drop_prescribed_role(&db, app_db, &role).await;
}

/// A till receipt row (#1042), as the upload writes it (#1040), uploaded by
/// `email`'s account to `group_id` — imported to the budget or not. Its key.
async fn insert_receipt(db: &PgPool, group_id: &str, email: &str, imported: bool) -> String {
    sqlx::query_scalar(
        "INSERT INTO receipts (group_id, uploaded_by, storage_key, mime_type, size_bytes,
                               store_name, purchased_on, imported_at)
         SELECT $1::uuid, id, 'receipts/' || $1 || '/' || gen_random_uuid(), 'image/jpeg', 42,
                'Carrefour', DATE '2026-11-30', CASE WHEN $3 THEN now() END
         FROM users WHERE email = $2
         RETURNING storage_key",
    )
    .bind(group_id)
    .bind(email)
    .bind(imported)
    .fetch_one(db)
    .await
    .unwrap()
}

/// #1042: the export lists the receipts the caller uploaded — what the
/// reading found, whether it was imported, and a presigned link to the
/// file, never its storage key — in their families and in one they left,
/// where the receipt is the only row left naming them (the `receipts`
/// branch of `account_export_group_ids()`, 0075). Another member's receipt
/// never comes out.
#[sqlx::test]
async fn export_lists_the_receipts_the_caller_uploaded(db: PgPool) {
    let router = test_router(db.clone());
    let owner_cookie =
        register_verify_login(&router, &db, "ticket-owner@example.test", "owner-password1").await;
    let left_group = create_group(&router, &owner_cookie, "Foyer Quitte").await;
    let member_cookie = register_verify_login(
        &router,
        &db,
        "ticket-member@example.test",
        "member-password1",
    )
    .await;
    join_group(&router, &owner_cookie, &member_cookie, &left_group).await;
    let own_group = create_group(&router, &member_cookie, "Foyer Garde").await;

    let left_key = insert_receipt(&db, &left_group, "ticket-member@example.test", false).await;
    let own_key = insert_receipt(&db, &own_group, "ticket-member@example.test", true).await;
    insert_receipt(&db, &left_group, "ticket-owner@example.test", true).await;

    let leave = call(
        &router,
        Method::POST,
        &format!("/groups/{left_group}/leave"),
        Some(&member_cookie),
        Some(serde_json::json!({})),
    )
    .await;
    assert_status(&leave, StatusCode::OK);

    let (role, app_db) = prescribed_role_pool(&db).await;
    let scoped_router = test_router(app_db.clone());
    for (label, r) in [("superuser", &router), ("prescribed role", &scoped_router)] {
        let export = call(
            r,
            Method::GET,
            "/account/export",
            Some(&member_cookie),
            None,
        )
        .await;
        assert_status(&export, StatusCode::OK);
        let doc = json_body(export).await;
        let receipts = doc["receipts"].as_array().unwrap();
        let groups: Vec<&str> = receipts
            .iter()
            .map(|r| r["group_id"].as_str().unwrap())
            .collect();
        assert_eq!(
            groups,
            [own_group.as_str(), left_group.as_str()],
            "{label}: the caller's receipts, current family first"
        );
        let own = &receipts[0];
        assert_eq!(own["store_name"], "Carrefour", "{label}");
        assert_eq!(own["purchased_on"], "2026-11-30", "{label}");
        assert_eq!(own["mime_type"], "image/jpeg", "{label}");
        assert_eq!(own["size_bytes"], 42, "{label}");
        assert!(own["imported_at"].is_string(), "{label}: {own}");
        assert!(receipts[1]["imported_at"].is_null(), "{label}");
        for (receipt, key) in receipts.iter().zip([&own_key, &left_key]) {
            let url = receipt["download_url"].as_str().unwrap();
            assert!(url.contains("X-Amz-Signature"), "{label}: {url}");
            assert!(url.contains(key.as_str()), "{label}: {url}");
            assert!(receipt.get("storage_key").is_none(), "{label}: {receipt}");
        }
    }
    drop(scoped_router);
    drop_prescribed_role(&db, app_db, &role).await;
}

async fn receipt_rows(db: &PgPool, key: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM receipts WHERE storage_key = $1")
        .bind(key)
        .fetch_one(db)
        .await
        .unwrap()
}

async fn object_exists(s3: &aws_sdk_s3::Client, bucket: &str, key: &str) -> bool {
    s3.head_object()
        .bucket(bucket)
        .key(key)
        .send()
        .await
        .is_ok()
}

/// #1042: deleting an account, then its family, leaves neither a receipt
/// row nor a receipt file. The account's purge, at the end of its 30 days,
/// takes the receipts it uploaded and their files; another member's stay.
/// The family's deletion by its owner takes the rest.
#[sqlx::test]
async fn deleting_the_account_or_the_family_leaves_no_receipt_row_nor_file(db: PgPool) {
    let Some((s3, bucket)) = common::real_minio_from_env() else {
        eprintln!(
            "skipping deleting_the_account_or_the_family_leaves_no_receipt_row_nor_file: \
             no MINIO_ENDPOINT/ACCESS_KEY/SECRET_KEY/BUCKET in the environment"
        );
        return;
    };
    let storage = manage_our_home::storage::Storage::new(s3.clone(), bucket.clone());
    let router = common::test_router_with_storage(db.clone(), storage.clone());
    let owner_cookie =
        register_verify_login(&router, &db, "purge-owner@example.test", "owner-password1").await;
    let group_id = create_group(&router, &owner_cookie, "Foyer Tickets").await;
    let member_cookie = register_verify_login(
        &router,
        &db,
        "purge-member@example.test",
        "member-password1",
    )
    .await;
    join_group(&router, &owner_cookie, &member_cookie, &group_id).await;

    let mut keys = Vec::new();
    for (email, imported) in [
        ("purge-member@example.test", false),
        ("purge-member@example.test", true),
        ("purge-owner@example.test", true),
    ] {
        let key = insert_receipt(&db, &group_id, email, imported).await;
        storage
            .put_object(&key, bytes::Bytes::from_static(b"ticket"), "image/jpeg")
            .await
            .unwrap();
        keys.push(key);
    }
    let (member_keys, owner_key) = (&keys[..2], &keys[2]);

    let delete = call(
        &router,
        Method::POST,
        "/account/delete",
        Some(&member_cookie),
        Some(serde_json::json!({"current_password": "member-password1"})),
    )
    .await;
    assert_status(&delete, StatusCode::OK);
    sqlx::query(
        "UPDATE users SET deletion_requested_at = now() - interval '31 days'
         WHERE email = 'purge-member@example.test'",
    )
    .execute(&db)
    .await
    .unwrap();
    manage_our_home::jobs::account_purge::purge_due_accounts_and_objects(&db, &storage)
        .await
        .unwrap();

    for key in member_keys {
        assert_eq!(receipt_rows(&db, key).await, 0, "{key}");
        assert!(!object_exists(&s3, &bucket, key).await, "{key}");
    }
    assert_eq!(receipt_rows(&db, owner_key).await, 1);
    assert!(object_exists(&s3, &bucket, owner_key).await);

    let res = call(
        &router,
        Method::DELETE,
        &format!("/groups/{group_id}"),
        Some(&owner_cookie),
        None,
    )
    .await;
    assert_status(&res, StatusCode::NO_CONTENT);
    assert_eq!(receipt_rows(&db, owner_key).await, 0);
    assert!(!object_exists(&s3, &bucket, owner_key).await);
}
