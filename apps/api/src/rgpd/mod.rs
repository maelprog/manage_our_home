pub mod export;

use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::{http::header, http::StatusCode, Json};
use chrono::Utc;
use manage_our_home_shared::validation::auth::{
    paris_day, terms_announced_on, AnnouncedTerms, TERMS_ANNOUNCED,
};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::audit;
use crate::auth::session::{scoped_tx, user_scoped_tx, AuthUser};
use crate::budget::can_access_budget;
use crate::error::AppResult;
use crate::groups::access::{min_role_for, Feature};
use crate::AppState;

/// GET /account/export — Art. 15 (accès) and Art. 20 (portabilité).
/// Self-service: a user can only ever export their own data (scoped by
/// `AuthUser`, no target-user parameter exists on this route).
///
/// Its scope is everything held that concerns the caller (#140): what they
/// created, what others did that names them (events they are assigned to,
/// audit entries targeting their account), their sessions, Google identity,
/// invitations, read markers and completions — and that in every group still
/// holding such a row, including a group they have left or were removed
/// from, since leaving deletes the membership and nothing else.
///
/// Every family-scoped category is fetched per group through `scoped_tx`
/// (RLS-enforced) and filtered at the SQL layer on the column that names the
/// caller, so this is never a "dump my whole family's data" endpoint. One
/// exception, by request (#532): the family's budget settings — its monthly
/// cap and its categories, which name no one — go to the members who reach
/// the budget (`can_access_budget`, the family's threshold since #865),
/// under `budget_settings`. Secrets
/// are left out: session ids (they are the session cookie), invitation and
/// email tokens, OAuth refresh tokens, attachment and profile photo storage
/// keys and ICS feed URLs. Attachments, till receipts (#1042) and the
/// profile photo come as metadata plus a short-lived presigned URL.
#[utoipa::path(
    get,
    path = "/account/export",
    tag = "account",
    responses(
        (status = 200, description = "Everything the account holds, as one JSON document (RGPD art. 15 and 20)", body = crate::api_docs::schemas::AccountExport),
        crate::api_docs::SessionErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn export_account(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<impl IntoResponse> {
    let profile = sqlx::query!(
        r#"SELECT id, email, email_verified, display_name, created_at, age_declared_at,
                  terms_accepted_version, terms_accepted_at, deletion_requested_at, is_superadmin, reminder_channel,
                  expiry_digest_hour, expiry_digest_enabled, notify_agenda_added, notify_agenda_changed,
                  notify_agenda_deleted, avatar_key,
                  (password_hash IS NOT NULL) AS "has_password!"
           FROM users WHERE id = $1"#,
        auth.user_id
    )
    .fetch_one(&state.db)
    .await?;
    let mut profile_json = json!({
        "id": profile.id,
        "email": profile.email,
        "email_verified": profile.email_verified,
        "display_name": profile.display_name,
        "created_at": profile.created_at,
        // #137: the art. 8 GDPR age declaration is data held about the person,
        // so art. 15 puts it in their export like the rest of the profile.
        // `null` for an account that never made one (Google sign-in, or an
        // account older than the declaration).
        "age_declared_at": profile.age_declared_at,
        // #319: the version of the CGU last accepted, and when. `null` for
        // an account that has accepted none yet.
        "terms_accepted_version": profile.terms_accepted_version,
        "terms_accepted_at": profile.terms_accepted_at,
        // Whether a password is set, never its hash.
        "has_password": profile.has_password,
        "deletion_requested_at": profile.deletion_requested_at,
        "is_superadmin": profile.is_superadmin,
        // #306: how their reminders reach them — `push`, `email`, `both`
        // or `none` (#853).
        "reminder_channel": profile.reminder_channel,
        // #700: the Paris hour of their daily expiry recap, 0 to 23, kept
        // with the recap off; #853: whether it is sent.
        "expiry_digest_hour": profile.expiry_digest_hour,
        "expiry_digest_enabled": profile.expiry_digest_enabled,
        // #853: whether they are told when another member adds, changes
        // or deletes an event (one setting for the three since #848).
        "notify_agenda_added": profile.notify_agenda_added,
        "notify_agenda_changed": profile.notify_agenda_changed,
        "notify_agenda_deleted": profile.notify_agenda_deleted,
    });
    // #467: the profile photo, as the attachments below: its type and a
    // presigned GET. No `avatar_key` field, though the key is in the
    // link's path, as for the attachments. `null` without a photo.
    profile_json["avatar"] = match &profile.avatar_key {
        Some(key) => {
            let url = state.storage.presigned_get_url(key).await;
            if let Err(error) = &url {
                tracing::warn!(%error, "export: avatar link not signed");
            }
            export::with_download_url(
                json!({ "content_type": crate::avatar::AVATAR_CONTENT_TYPE }),
                url,
            )
        }
        None => Value::Null,
    };

    // "My groups" are read from the caller's own `group_members` rows, with
    // role and joined_at in the same query (issue #209, as `list_groups` since
    // #205). The membership filter is written here and does not rest on RLS:
    // under a role that bypasses it (the superuser of the `e2e` job and of
    // infra/docker-compose.yml) an unfiltered `SELECT … FROM groups` returned
    // every group of the database. Under the role apps/api/README.md
    // prescribes, the policies of 0014 (`group_members_self_read`,
    // `groups_membership_read`) let these rows through with only
    // `app.user_id` set, and apply the same filter a second time.
    //
    // The groups the caller no longer belongs to but that still hold a row
    // naming them come from `account_export_group_ids()` (0019, #140): the
    // runtime role cannot see across families, and that function answers
    // with group ids only, for the user of `app.user_id` only. The content
    // tables still require `app.group_id`, hence one `scoped_tx` per group
    // below.
    let mut group_tx = user_scoped_tx(&state.db, auth.user_id).await?;
    let memberships = sqlx::query!(
        r#"SELECT g.id, g.name, g.school_zone, g.alsace_moselle,
                  gm.role AS "role: String", gm.joined_at,
                  (g.created_by = $1) AS "created_by_me!",
                  gm.ownership_inherited_at, gm.ownership_inherited_reason,
                  gm.ownership_notice_seen_at, gm.ownership_email_sent_at
           FROM group_members gm
           JOIN groups g ON g.id = gm.group_id
           WHERE gm.user_id = $1
           ORDER BY g.name"#,
        auth.user_id
    )
    .fetch_all(&mut *group_tx)
    .await?;
    let holding_my_rows = sqlx::query_scalar!(
        r#"SELECT id AS "id!" FROM account_export_group_ids() AS id ORDER BY 1"#
    )
    .fetch_all(&mut *group_tx)
    .await?;
    // Invitations addressed to the caller's email, from any group — members
    // or not. Read through `account_export_received_invitations()` (0019):
    // the invitation itself, without its token, and nothing else of the
    // group.
    let received = sqlx::query!(
        r#"SELECT id AS "id!", group_id AS "group_id!", group_name AS "group_name!",
                  invited_by AS "invited_by!", invited_email AS "invited_email!",
                  created_at AS "created_at!", expires_at AS "expires_at!"
           FROM account_export_received_invitations()"#
    )
    .fetch_all(&mut *group_tx)
    .await?;
    group_tx.commit().await?;

    let member_of: Vec<Uuid> = memberships.iter().map(|m| m.id).collect();
    let scope = export::export_scope(&member_of, &holding_my_rows);

    let mut c = export::ExportCategories {
        invitations_received: received
            .into_iter()
            .map(|i| {
                json!({
                    "id": i.id, "group_id": i.group_id, "group_name": i.group_name,
                    "invited_by": i.invited_by, "invited_email": i.invited_email,
                    "created_at": i.created_at, "expires_at": i.expires_at,
                })
            })
            .collect(),
        ..Default::default()
    };
    for m in &memberships {
        c.group_memberships.push(json!({
            "group_id": m.id,
            "name": m.name,
            "role": m.role,
            "joined_at": m.joined_at,
            "created_by_me": m.created_by_me,
            // #323: when and why the membership became the group's owner
            // without asking, and when that was announced.
            "ownership_inherited_at": m.ownership_inherited_at,
            "ownership_inherited_reason": m.ownership_inherited_reason,
            "ownership_notice_seen_at": m.ownership_notice_seen_at,
            "ownership_email_sent_at": m.ownership_email_sent_at,
            // #561: the family's calendar settings.
            "school_zone": m.school_zone,
            "alsace_moselle": m.alsace_moselle,
        }));
    }
    // (storage_key, the attachment's JSON) — presigned once every group has
    // been read, outside any transaction.
    let mut attachments: Vec<(String, Value)> = Vec::new();
    // The same for the receipts (#1042).
    let mut receipts: Vec<(String, Value)> = Vec::new();

    for group in &scope {
        let group_id = group.group_id;
        let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;

        if !group.is_member {
            // Deleted since `account_export_group_ids()` answered: its
            // content went with it (ON DELETE CASCADE), nothing to read.
            let Some(former) = sqlx::query!(
                r#"SELECT name, (created_by = $2) AS "created_by_me!" FROM groups WHERE id = $1"#,
                group_id,
                auth.user_id
            )
            .fetch_optional(&mut *tx)
            .await?
            else {
                tx.commit().await?;
                continue;
            };
            c.former_groups.push(json!({
                "group_id": group_id,
                "name": former.name,
                "created_by_me": former.created_by_me,
            }));
        }

        let events = sqlx::query!(
            r#"SELECT id, group_id, title, description, location, starts_at, ends_at, all_day, is_task, completed_at, rrule, exdates, is_private, created_at
               FROM events WHERE group_id = $1 AND created_by = $2 ORDER BY created_at"#,
            group_id,
            auth.user_id
        )
        .fetch_all(&mut *tx)
        .await?;
        c.agenda_events.extend(events.into_iter().map(|e| {
            json!({
                "id": e.id, "group_id": e.group_id, "title": e.title, "description": e.description,
                "location": e.location, "starts_at": e.starts_at, "ends_at": e.ends_at,
                "all_day": e.all_day, "is_task": e.is_task, "completed_at": e.completed_at,
                "rrule": e.rrule, "exdates": e.exdates, "is_private": e.is_private,
                "created_at": e.created_at,
            })
        }));

        // Art. 15: being assigned to an event is data about the person,
        // whoever created the event and whoever made the assignment.
        let assignments = sqlx::query!(
            r#"SELECT e.id, e.group_id, e.title, e.description, e.location, e.starts_at, e.ends_at,
                      e.all_day, e.is_task, e.completed_at, e.rrule, e.exdates, e.is_private, ea.created_at AS assigned_at
               FROM event_assignees ea JOIN events e ON e.id = ea.event_id
               WHERE e.group_id = $1 AND ea.user_id = $2 ORDER BY ea.created_at"#,
            group_id,
            auth.user_id
        )
        .fetch_all(&mut *tx)
        .await?;
        c.event_assignments.extend(assignments.into_iter().map(|e| {
            json!({
                "event_id": e.id, "group_id": e.group_id, "title": e.title,
                "description": e.description, "location": e.location,
                "starts_at": e.starts_at, "ends_at": e.ends_at, "all_day": e.all_day,
                "is_task": e.is_task, "completed_at": e.completed_at, "rrule": e.rrule,
                "exdates": e.exdates, "is_private": e.is_private, "assigned_at": e.assigned_at,
            })
        }));

        // Reminders carry no author: they belong to the event, and go to
        // its creator (`jobs::scheduled_notifications`), on the channel of
        // the creator's account (`profile.reminder_channel`, #306).
        let reminders = sqlx::query!(
            r#"SELECT r.id, r.event_id, r.offset_minutes, r.created_at
               FROM event_reminders r JOIN events e ON e.id = r.event_id
               WHERE e.group_id = $1 AND e.created_by = $2 ORDER BY r.created_at"#,
            group_id,
            auth.user_id
        )
        .fetch_all(&mut *tx)
        .await?;
        c.event_reminders.extend(reminders.into_iter().map(|r| {
            json!({
                "id": r.id, "event_id": r.event_id, "group_id": group_id,
                "offset_minutes": r.offset_minutes, "created_at": r.created_at,
            })
        }));

        let notifications = sqlx::query!(
            r#"SELECT sn.id, sn.event_id, sn.occurrence_at, sn.fire_at, sn.status, sn.attempts,
                      sn.last_error, sn.created_at
               FROM scheduled_notifications sn JOIN events e ON e.id = sn.event_id
               WHERE e.group_id = $1 AND e.created_by = $2 ORDER BY sn.fire_at"#,
            group_id,
            auth.user_id
        )
        .fetch_all(&mut *tx)
        .await?;
        c.reminder_notifications
            .extend(notifications.into_iter().map(|n| {
                json!({
                    "id": n.id, "event_id": n.event_id, "group_id": group_id,
                    "occurrence_at": n.occurrence_at, "fire_at": n.fire_at,
                    "status": n.status, "attempts": n.attempts,
                    "last_error": n.last_error, "created_at": n.created_at,
                })
            }));

        let attachment_rows = sqlx::query!(
            // Through the function, not the table: a private event the caller
            // was taken off is hidden by RLS, and their attachment with it (#620).
            r#"SELECT id AS "id!", event_id AS "event_id!", storage_key AS "storage_key!",
                      filename AS "filename!", mime_type AS "mime_type!",
                      size_bytes AS "size_bytes!", created_at AS "created_at!"
               FROM account_export_event_attachments($1)"#,
            group_id
        )
        .fetch_all(&mut *tx)
        .await?;
        attachments.extend(attachment_rows.into_iter().map(|a| {
            (
                a.storage_key,
                json!({
                    "id": a.id, "event_id": a.event_id, "group_id": group_id,
                    "filename": a.filename, "mime_type": a.mime_type,
                    "size_bytes": a.size_bytes, "created_at": a.created_at,
                }),
            )
        }));

        // The till receipts the caller uploaded (#1042): what the reading
        // found on them, and the file, like an attachment's.
        let receipt_rows = sqlx::query!(
            r#"SELECT id, storage_key, mime_type, size_bytes, store_name, purchased_on,
                      created_at, imported_at
               FROM receipts WHERE group_id = $1 AND uploaded_by = $2 ORDER BY created_at, id"#,
            group_id,
            auth.user_id
        )
        .fetch_all(&mut *tx)
        .await?;
        receipts.extend(receipt_rows.into_iter().map(|r| {
            (
                r.storage_key,
                json!({
                    "id": r.id, "group_id": group_id, "mime_type": r.mime_type,
                    "size_bytes": r.size_bytes, "store_name": r.store_name,
                    "purchased_on": r.purchased_on, "created_at": r.created_at,
                    "imported_at": r.imported_at,
                }),
            )
        }));

        let completions = sqlx::query!(
            // Same reason as the attachments above (#620).
            r#"SELECT event_id AS "event_id!", occurrence_at AS "occurrence_at!",
                      completed_at AS "completed_at!"
               FROM account_export_event_completions($1)"#,
            group_id
        )
        .fetch_all(&mut *tx)
        .await?;
        c.event_completions.extend(completions.into_iter().map(|x| {
            json!({
                "event_id": x.event_id, "group_id": group_id,
                "occurrence_at": x.occurrence_at, "completed_at": x.completed_at,
            })
        }));

        let stocks = sqlx::query!(
            r#"SELECT id, group_id, name, category, quantity, unit, reorder_threshold, expires_on, barcode, created_at
               FROM stock_items WHERE group_id = $1 AND created_by = $2 ORDER BY created_at"#,
            group_id,
            auth.user_id
        )
        .fetch_all(&mut *tx)
        .await?;
        c.stock_items.extend(stocks.into_iter().map(|s| {
            json!({
                "id": s.id, "group_id": s.group_id, "name": s.name, "category": s.category,
                "quantity": s.quantity, "unit": s.unit, "reorder_threshold": s.reorder_threshold,
                "expires_on": s.expires_on, "barcode": s.barcode, "created_at": s.created_at,
            })
        }));

        let recipe_rows = sqlx::query!(
            r#"SELECT id, group_id, name, instructions, source_url, servings, duration_minutes,
                      required_equipment, created_at
               FROM recipes WHERE group_id = $1 AND created_by = $2 ORDER BY created_at"#,
            group_id,
            auth.user_id
        )
        .fetch_all(&mut *tx)
        .await?;
        // A recipe is its ingredients as much as its method: they go with it.
        let ingredient_rows = sqlx::query!(
            r#"SELECT ri.recipe_id, ri.name, ri.quantity, ri.unit, ri.is_optional, ri.seasonal_months
               FROM recipe_ingredients ri JOIN recipes r ON r.id = ri.recipe_id
               WHERE r.group_id = $1 AND r.created_by = $2
               ORDER BY ri.recipe_id, ri.name"#,
            group_id,
            auth.user_id
        )
        .fetch_all(&mut *tx)
        .await?;
        let recipes_json = recipe_rows
            .into_iter()
            .map(|r| {
                json!({
                    "id": r.id, "group_id": r.group_id, "name": r.name,
                    "instructions": r.instructions, "source_url": r.source_url,
                    "servings": r.servings, "duration_minutes": r.duration_minutes,
                    "required_equipment": r.required_equipment, "created_at": r.created_at,
                })
            })
            .collect();
        let ingredients = ingredient_rows
            .into_iter()
            .map(|i| {
                (
                    i.recipe_id,
                    json!({
                        "name": i.name, "quantity": i.quantity, "unit": i.unit,
                        "is_optional": i.is_optional, "seasonal_months": i.seasonal_months,
                    }),
                )
            })
            .collect();
        c.recipes
            .extend(export::nest_ingredients(recipes_json, ingredients));

        let meals = sqlx::query!(
            r#"SELECT id, group_id, recipe_id, eaten_on, created_at, taste, taste_note
               FROM meal_history WHERE group_id = $1 AND created_by = $2 ORDER BY created_at"#,
            group_id,
            auth.user_id
        )
        .fetch_all(&mut *tx)
        .await?;
        c.meal_history.extend(meals.into_iter().map(|m| {
            json!({
                "id": m.id, "group_id": m.group_id, "recipe_id": m.recipe_id,
                "eaten_on": m.eaten_on, "created_at": m.created_at,
                "taste": m.taste, "taste_note": m.taste_note,
            })
        }));

        let selections = sqlx::query!(
            r#"SELECT id, group_id, recipe_id, status, servings, created_at, updated_at
               FROM recipe_selections WHERE group_id = $1 AND created_by = $2
               ORDER BY created_at, id"#,
            group_id,
            auth.user_id
        )
        .fetch_all(&mut *tx)
        .await?;
        c.recipe_selections.extend(selections.into_iter().map(|s| {
            json!({
                "id": s.id, "group_id": s.group_id, "recipe_id": s.recipe_id,
                "status": s.status, "servings": s.servings,
                "created_at": s.created_at, "updated_at": s.updated_at,
            })
        }));

        let groceries = sqlx::query!(
            r#"SELECT id, group_id, name, quantity, unit, checked, source, created_at
               FROM grocery_items WHERE group_id = $1 AND created_by = $2 ORDER BY created_at"#,
            group_id,
            auth.user_id
        )
        .fetch_all(&mut *tx)
        .await?;
        c.grocery_items.extend(groceries.into_iter().map(|g| {
            json!({
                "id": g.id, "group_id": g.group_id, "name": g.name, "quantity": g.quantity,
                "unit": g.unit, "checked": g.checked, "source": g.source, "created_at": g.created_at,
            })
        }));

        // The expenses the person wrote down, and those they paid (#638),
        // whoever wrote them down: both name them.
        let budget_rows = sqlx::query!(
            r#"SELECT id, group_id, name, amount_cents, spent_at, category_id, paid_by, created_at,
                      ARRAY(SELECT l.grocery_item_id FROM budget_entry_grocery_items l
                            WHERE l.entry_id = b.id AND l.group_id = b.group_id
                            ORDER BY l.grocery_item_id) AS "grocery_item_ids!"
               FROM budget_entries b
               WHERE group_id = $1 AND (created_by = $2 OR paid_by = $2)
               ORDER BY created_at"#,
            group_id,
            auth.user_id
        )
        .fetch_all(&mut *tx)
        .await?;
        c.budget_entries.extend(budget_rows.into_iter().map(|b| {
            json!({
                "id": b.id, "group_id": b.group_id, "name": b.name,
                "amount": b.amount_cents as f64 / 100.0, "spent_at": b.spent_at,
                "category_id": b.category_id, "paid_by": b.paid_by,
                "grocery_item_ids": b.grocery_item_ids, "created_at": b.created_at,
            })
        }));

        // The family's budget settings (#532), to a current member who
        // reaches the budget only (the family's threshold, #865): a member
        // under it — or someone who has left — is not told the family has a
        // budget, as on the routes.
        let role = memberships
            .iter()
            .find(|m| m.id == group_id)
            .map(|m| m.role.as_str());
        let reaches_budget = match role {
            Some(role) => {
                let min_role = min_role_for(&mut tx, group_id, Feature::Budget).await?;
                can_access_budget(role, &min_role)
            }
            None => false,
        };
        if group.is_member && reaches_budget {
            let cap = sqlx::query_scalar!(
                "SELECT monthly_cap_cents FROM budget_settings WHERE group_id = $1",
                group_id
            )
            .fetch_optional(&mut *tx)
            .await?
            .flatten();
            let categories = sqlx::query!(
                r#"SELECT id, name, color, monthly_cap_cents, created_at, updated_at
                   FROM budget_categories WHERE group_id = $1 ORDER BY lower(name)"#,
                group_id
            )
            .fetch_all(&mut *tx)
            .await?;
            let categories = categories
                .into_iter()
                .map(|k| {
                    json!({
                        "id": k.id, "name": k.name, "color": k.color,
                        "monthly_cap": k.monthly_cap_cents.map(|c| c as f64 / 100.0),
                        "created_at": k.created_at, "updated_at": k.updated_at,
                    })
                })
                .collect();
            c.budget_settings
                .extend(export::budget_settings_entry(group_id, cap, categories));
        }

        let message_rows = sqlx::query!(
            r#"SELECT id, group_id, pgp_sym_decrypt(content, $3) as "content!", reply_to_id,
                      edited_at, created_at
               FROM messages WHERE group_id = $1 AND created_by = $2 ORDER BY created_at"#,
            group_id,
            auth.user_id,
            state.message_encryption_key,
        )
        .fetch_all(&mut *tx)
        .await?;
        c.messages.extend(message_rows.into_iter().map(|m| {
            json!({
                "id": m.id, "group_id": m.group_id, "content": m.content,
                "reply_to_id": m.reply_to_id,
                "edited_at": m.edited_at, "created_at": m.created_at,
            })
        }));

        let read_state = sqlx::query!(
            "SELECT last_read_at FROM message_read_state WHERE group_id = $1 AND user_id = $2",
            group_id,
            auth.user_id
        )
        .fetch_optional(&mut *tx)
        .await?;
        c.message_read_state.extend(
            read_state.map(|r| json!({ "group_id": group_id, "last_read_at": r.last_read_at })),
        );

        // The ICS feed URL is a bearer credential (see 0010's migration
        // comment / `google_calendar::imports`'s doc comment on why the
        // `GET` endpoint never returns it decrypted either) — export
        // includes the import's metadata but not the secret URL itself.
        let calendar_rows = sqlx::query!(
            r#"SELECT id, group_id, label, last_imported_at, created_at
               FROM calendar_imports WHERE group_id = $1 AND created_by = $2 ORDER BY created_at"#,
            group_id,
            auth.user_id
        )
        .fetch_all(&mut *tx)
        .await?;
        c.calendar_imports
            .extend(calendar_rows.into_iter().map(|ci| {
                json!({
                    "id": ci.id, "group_id": ci.group_id, "label": ci.label,
                    "last_imported_at": ci.last_imported_at, "created_at": ci.created_at,
                })
            }));

        // Every one still held — pending, or expired and not yet purged
        // (`jobs::retention_purge`, 30 days). Accepting an invitation deletes
        // it (`groups::accept_invitation`); the membership's `joined_at` is
        // what remains of it. The token is the link itself: left out, like every
        // bearer secret here.
        let sent = sqlx::query!(
            r#"SELECT id, invited_email, created_at, expires_at, consumed_at
               FROM invitations WHERE group_id = $1 AND created_by = $2 ORDER BY created_at"#,
            group_id,
            auth.user_id
        )
        .fetch_all(&mut *tx)
        .await?;
        c.invitations_sent.extend(sent.into_iter().map(|i| {
            json!({
                "id": i.id, "group_id": group_id, "invited_email": i.invited_email,
                "created_at": i.created_at, "expires_at": i.expires_at,
                "consumed_at": i.consumed_at,
            })
        }));

        tx.commit().await?;
    }

    // The bytes are not inlined: a presigned GET, valid for
    // `storage::PRESIGNED_URL_TTL`, like the one the agenda hands out.
    // One that cannot be signed keeps its metadata, with a `null` link,
    // rather than failing the whole export.
    for (storage_key, attachment) in attachments {
        let url = state.storage.presigned_get_url(&storage_key).await;
        if let Err(error) = &url {
            tracing::warn!(%error, "export: attachment link not signed");
        }
        c.event_attachments
            .push(export::with_download_url(attachment, url));
    }
    for (storage_key, receipt) in receipts {
        let url = state.storage.presigned_get_url(&storage_key).await;
        if let Err(error) = &url {
            tracing::warn!(%error, "export: receipt link not signed");
        }
        c.receipts.push(export::with_download_url(receipt, url));
    }

    // Account-level tables, not family-scoped and not under RLS.
    let sessions = sqlx::query!(
        r#"SELECT created_at, last_seen_at, expires_at, revoked_at, restricted, client
           FROM sessions WHERE user_id = $1 ORDER BY created_at"#,
        auth.user_id
    )
    .fetch_all(&state.db)
    .await?;
    c.sessions = sessions
        .into_iter()
        .map(|s| {
            json!({
                "created_at": s.created_at, "last_seen_at": s.last_seen_at,
                "expires_at": s.expires_at, "revoked_at": s.revoked_at,
                "restricted": s.restricted, "client": s.client,
            })
        })
        .collect();

    let identities = sqlx::query!(
        r#"SELECT provider, provider_user_id, linked_at
           FROM oauth_identities WHERE user_id = $1 ORDER BY linked_at"#,
        auth.user_id
    )
    .fetch_all(&state.db)
    .await?;
    c.oauth_identities = identities
        .into_iter()
        .map(|o| {
            json!({
                "provider": o.provider, "provider_user_id": o.provider_user_id,
                "linked_at": o.linked_at,
            })
        })
        .collect();

    let verifications = sqlx::query!(
        r#"SELECT created_at, expires_at, consumed_at
           FROM email_verification_tokens WHERE user_id = $1 ORDER BY created_at"#,
        auth.user_id
    )
    .fetch_all(&state.db)
    .await?;
    c.email_verifications = verifications
        .into_iter()
        .map(|t| {
            json!({
                "created_at": t.created_at, "expires_at": t.expires_at,
                "consumed_at": t.consumed_at,
            })
        })
        .collect();

    let resets = sqlx::query!(
        r#"SELECT created_at, expires_at, consumed_at
           FROM password_reset_tokens WHERE user_id = $1 ORDER BY created_at"#,
        auth.user_id
    )
    .fetch_all(&state.db)
    .await?;
    c.password_resets = resets
        .into_iter()
        .map(|t| {
            json!({
                "created_at": t.created_at, "expires_at": t.expires_at,
                "consumed_at": t.consumed_at,
            })
        })
        .collect();

    // The caller's own actions, and those of others that name them — on
    // their account, on their role in a group, a group handed to them —
    // without the other actor's id.
    let audit_rows = sqlx::query!(
        r#"SELECT occurred_at, action, target_type, target_id, metadata,
                  (actor_user_id IS NOT DISTINCT FROM $1) AS "by_me!"
           FROM audit_log
           WHERE actor_user_id = $1
              OR (target_type IN ('user', 'group_member') AND target_id = $1::text)
              OR metadata->>'new_owner_id' = $1::text
           ORDER BY occurred_at, id"#,
        auth.user_id
    )
    .fetch_all(&state.db)
    .await?;
    c.audit_log = audit_rows
        .into_iter()
        .map(|a| {
            json!({
                "occurred_at": a.occurred_at, "action": a.action,
                "target_type": a.target_type, "target_id": a.target_id,
                "metadata": a.metadata, "by_me": a.by_me,
            })
        })
        .collect();

    // The devices subscribed to reminder notifications (#306), endpoint
    // included: it is the push service's address for that device, held
    // about the person like the rest. Unlike a session id it is no key —
    // a push service refuses any message to it not signed with this
    // server's VAPID key. Its two keys (`p256dh`, `auth`, #862) are left
    // out, like the ICS feed URL above: they only encrypt the payload for
    // the browser that made them and keeps them, and `auth` is a secret.
    // The privacy policy declares the exception (#961). An Android device
    // (`platform` 'fcm', #1002) has its FCM registration token as
    // `endpoint`, and no keys: FCM takes a message to it only from a
    // holder of the Firebase project's service account.
    let devices = sqlx::query!(
        r#"SELECT platform, endpoint, created_at, last_seen_at, last_success_at,
                  consecutive_failures, failing_since, pending_push_kind, pending_pushes,
                  pending_until
           FROM push_subscriptions WHERE user_id = $1 ORDER BY created_at"#,
        auth.user_id
    )
    .fetch_all(&state.db)
    .await?;
    c.push_subscriptions = devices
        .into_iter()
        .map(|d| {
            json!({
                "platform": d.platform, "endpoint": d.endpoint,
                "created_at": d.created_at, "last_success_at": d.last_success_at,
                "last_seen_at": d.last_seen_at, "consecutive_failures": d.consecutive_failures,
                "failing_since": d.failing_since, "pending_push_kind": d.pending_push_kind,
                "pending_pushes": d.pending_pushes, "pending_until": d.pending_until,
            })
        })
        .collect();

    // The notification centre (#534): under the recipient policy of 0036,
    // hence `app.user_id`, and filtered on the caller a second time. Every
    // family's, and the invitations' from a family the caller is not in.
    let mut notifications_tx = user_scoped_tx(&state.db, auth.user_id).await?;
    let notifications = sqlx::query!(
        r#"SELECT group_id, kind, object_id, body, read_at, created_at
           FROM notifications WHERE user_id = $1 ORDER BY created_at, id"#,
        auth.user_id
    )
    .fetch_all(&mut *notifications_tx)
    .await?;
    notifications_tx.commit().await?;
    c.notifications = notifications
        .into_iter()
        .map(|n| {
            json!({
                "group_id": n.group_id, "kind": n.kind, "object_id": n.object_id,
                "body": n.body, "read_at": n.read_at, "created_at": n.created_at,
            })
        })
        .collect();

    // The food constraints (#817): the caller's allergies, each with the
    // levels set for it, and dislikes. Under the holder policies of 0057,
    // hence `app.user_id`, and filtered on the caller a second time.
    let mut constraints_tx = user_scoped_tx(&state.db, auth.user_id).await?;
    let allergies = sqlx::query!(
        r#"SELECT a.tag, a.created_at,
                  COALESCE(jsonb_agg(jsonb_build_object('group_id', s.group_id, 'share', s.share)
                                     ORDER BY s.group_id)
                           FILTER (WHERE s.group_id IS NOT NULL), '[]') AS "sharing!"
           FROM user_allergies a
           LEFT JOIN allergy_sharing s ON s.user_id = a.user_id AND s.tag = a.tag
           WHERE a.user_id = $1
           GROUP BY a.tag, a.created_at
           ORDER BY a.created_at, a.tag"#,
        auth.user_id
    )
    .fetch_all(&mut *constraints_tx)
    .await?;
    let dislikes = sqlx::query!(
        r#"SELECT tag, created_at FROM user_dislikes WHERE user_id = $1
           ORDER BY created_at, tag"#,
        auth.user_id
    )
    .fetch_all(&mut *constraints_tx)
    .await?;
    constraints_tx.commit().await?;
    c.allergies = allergies
        .into_iter()
        .map(|a| json!({"tag": a.tag, "created_at": a.created_at, "sharing": a.sharing}))
        .collect();
    c.dislikes = dislikes
        .into_iter()
        .map(|d| json!({"tag": d.tag, "created_at": d.created_at}))
        .collect();

    // The recipes the caller published to the shared library (#905). Who
    // published what is readable by its publisher alone (0066), hence
    // `app.user_id`, and filtered on the caller a second time.
    let mut library_tx = user_scoped_tx(&state.db, auth.user_id).await?;
    let publications = sqlx::query!(
        r#"SELECT l.id, l.name, l.instructions, l.source_url, l.servings, l.duration_minutes,
                  l.published_at, l.updated_at, p.source_recipe_id
           FROM library_recipes l
           JOIN library_recipe_publishers p ON p.library_recipe_id = l.id
           WHERE p.user_id = $1
           ORDER BY l.published_at, l.id"#,
        auth.user_id
    )
    .fetch_all(&mut *library_tx)
    .await?;
    // The reports the caller made on publications (#908), readable by
    // their reporter alone (0068).
    let reports = sqlx::query!(
        r#"SELECT id, library_recipe_id, reason, comment, created_at, resolution, closed_at
           FROM library_reports WHERE reporter_id = $1
           ORDER BY created_at, id"#,
        auth.user_id
    )
    .fetch_all(&mut *library_tx)
    .await?;
    let library_ingredients = sqlx::query!(
        r#"SELECT i.library_recipe_id, i.name, i.quantity, i.unit, i.is_optional,
                  i.seasonal_months
           FROM library_ingredients i
           JOIN library_recipe_publishers p ON p.library_recipe_id = i.library_recipe_id
           WHERE p.user_id = $1
           ORDER BY i.library_recipe_id, i.position"#,
        auth.user_id
    )
    .fetch_all(&mut *library_tx)
    .await?;
    library_tx.commit().await?;
    c.library_reports = reports
        .into_iter()
        .map(|r| {
            json!({
                "id": r.id, "library_recipe_id": r.library_recipe_id, "reason": r.reason,
                "comment": r.comment, "created_at": r.created_at,
                "resolution": r.resolution, "closed_at": r.closed_at,
            })
        })
        .collect();
    c.library_recipes = export::nest_ingredients(
        publications
            .into_iter()
            .map(|l| {
                json!({
                    "id": l.id, "name": l.name, "instructions": l.instructions,
                    "source_url": l.source_url, "servings": l.servings, "duration_minutes": l.duration_minutes,
                    "source_recipe_id": l.source_recipe_id,
                    "published_at": l.published_at, "updated_at": l.updated_at,
                })
            })
            .collect(),
        library_ingredients
            .into_iter()
            .map(|i| {
                (
                    i.library_recipe_id,
                    json!({
                        "name": i.name, "quantity": i.quantity, "unit": i.unit,
                        "is_optional": i.is_optional, "seasonal_months": i.seasonal_months,
                    }),
                )
            })
            .collect(),
    );

    let doc = export::build_export(profile_json, c);

    let mut audit_tx = crate::db::begin(&state.db).await?;
    audit::record(
        &mut audit_tx,
        Some(auth.user_id),
        "account_data_exported",
        "user",
        &auth.user_id.to_string(),
        json!({}),
    )
    .await?;
    audit_tx.commit().await?;

    Ok(Json(doc))
}

/// GET /privacy-policy — static document, no auth required (a prospective
/// user needs to be able to read it before registering). Content lives in
/// `docs/privacy-policy.md` (repo root) and is compiled into the binary via
/// `include_str!`, so there's no filesystem dependency at runtime and no
/// drift between what's deployed and what's in source control.
const PRIVACY_POLICY_MD: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/privacy-policy.md"
));

#[utoipa::path(
    get,
    path = "/privacy-policy",
    tag = "legal",
    responses(
        (status = 200, description = "The privacy policy, in Markdown", body = String, content_type = "text/markdown"),
        crate::api_docs::PublicErrors,
    ),
)]
pub async fn privacy_policy() -> Response {
    markdown_document(PRIVACY_POLICY_MD)
}

/// GET /legal-notice — the LCEN art. 1-1 notice (publisher, publication
/// director, host), and GET /terms-of-service — the CGU (#132). Same three
/// properties as the privacy policy above, for the same reasons: public, no
/// session, compiled in from `docs/` so the served text and the versioned one
/// cannot drift.
///
/// They live in this module rather than one of their own because what groups
/// the three is the way they are served, not the regulation behind them: one
/// `include_str!`, one public route, one markdown response, rendered by
/// `apps/web` with the same `validation::rgpd::render_markdown`.
const LEGAL_NOTICE_MD: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/legal-notice.md"
));

const TERMS_OF_SERVICE_MD: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/terms-of-service.md"
));

#[utoipa::path(
    get,
    path = "/legal-notice",
    tag = "legal",
    responses(
        (status = 200, description = "The legal notice, in Markdown", body = String, content_type = "text/markdown"),
        crate::api_docs::PublicErrors,
    ),
)]
pub async fn legal_notice() -> Response {
    markdown_document(LEGAL_NOTICE_MD)
}

/// `GET /terms-of-service` serves the text in force today (#367): the
/// announced one from its date, `docs/terms-of-service.md` before. The day
/// is read on every request, and the response is marked `no-cache`, so no
/// copy kept by a browser or a proxy outlives the switch.
#[utoipa::path(
    get,
    path = "/terms-of-service",
    tag = "legal",
    responses(
        (status = 200, description = "The CGU in force, in Markdown", body = String, content_type = "text/markdown"),
        crate::api_docs::PublicErrors,
    ),
)]
pub async fn terms_of_service() -> Response {
    let in_force = crate::auth::terms_acceptance::terms_in_force_now();
    not_cached(markdown_document(terms_markdown(in_force, TERMS_ANNOUNCED)))
}

/// The text of the version `in_force`: `announced`'s once it is that
/// version, `docs/terms-of-service.md` otherwise.
fn terms_markdown(in_force: &str, announced: Option<AnnouncedTerms>) -> &'static str {
    match announced {
        Some(announced) if announced.version == in_force => announced.markdown,
        _ => TERMS_OF_SERVICE_MD,
    }
}

/// `GET /terms-of-service/announced` — the version announced and not yet in
/// force (#367), so it can be read before it applies; 404 when there is
/// none, which is also the case from its date on: it is then the text
/// `/terms-of-service` serves. `no-cache` for the same reason.
#[utoipa::path(
    get,
    path = "/terms-of-service/announced",
    tag = "legal",
    responses(
        (status = 200, description = "The next version of the CGU, announced but not yet in force, in Markdown", body = String, content_type = "text/markdown"),
        (status = 404, description = "No version is announced (empty body)"),
        crate::api_docs::PublicErrors,
    ),
)]
pub async fn announced_terms_of_service() -> Response {
    match terms_announced_on(paris_day(Utc::now())) {
        Some(announced) => not_cached(markdown_document(announced.markdown)),
        None => not_cached(StatusCode::NOT_FOUND.into_response()),
    }
}

/// Marks a CGU response as one a cache must revalidate before reusing: the
/// text behind the same URL changes on a date, not on a deploy (#367).
fn not_cached(mut response: Response) -> Response {
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-cache"),
    );
    response
}

/// The one response shape these three documents share. `text/markdown` and not
/// HTML: rendering is `apps/web`'s job, and the API stays the single source of
/// the text itself.
fn markdown_document(md: &'static str) -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/markdown; charset=utf-8")],
        md,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANNOUNCED: AnnouncedTerms = AnnouncedTerms {
        version: "2026-12-01",
        markdown: "# Conditions générales d'utilisation — annoncées\n",
    };

    /// #367: from its date, `/terms-of-service` serves the announced text.
    #[test]
    fn the_announced_text_is_served_once_in_force() {
        assert_eq!(
            terms_markdown("2026-12-01", Some(ANNOUNCED)),
            ANNOUNCED.markdown
        );
    }

    /// Before its date, the text in force is still `docs/terms-of-service.md`.
    #[test]
    fn the_current_text_is_served_until_then() {
        assert_eq!(
            terms_markdown("2026-10-04", Some(ANNOUNCED)),
            TERMS_OF_SERVICE_MD
        );
        assert_eq!(terms_markdown("2026-10-04", None), TERMS_OF_SERVICE_MD);
    }
}
