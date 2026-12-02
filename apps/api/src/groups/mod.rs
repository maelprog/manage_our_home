pub mod access;
pub mod succession;

use axum::extract::{Path, State};
use axum::response::IntoResponse;
use axum::{http::StatusCode, Json};
use chrono::{Duration, Utc};
use manage_our_home_shared::dto::groups::GroupMemberProfile;
use manage_our_home_shared::validation::auth::{normalize_email, validate_email_ascii};
use manage_our_home_shared::validation::groups::{Accent, SchoolZone};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::agenda::attachments;
use crate::audit;
use crate::auth::session::{scoped_tx, token_scoped_tx, user_scoped_tx, AuthUser};
use crate::auth::token::{new_token, token_hash};
use crate::error::{AppError, AppResult};
use crate::notifications::center;
use crate::AppState;

const MAX_GROUPS_PER_USER: i64 = 10;
pub const INVITATION_TTL_DAYS: i64 = 7;

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreateGroupRequest {
    pub name: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct GroupResponse {
    pub id: Uuid,
    pub name: String,
    pub accent: String,
    /// #561: the family's school-holiday zone, `A`, `B`, `C`, or `None`.
    pub school_zone: Option<String>,
    /// #561: whether the family keeps the Alsace-Moselle public holidays.
    pub alsace_moselle: bool,
}

/// AC #9: the creator becomes owner+admin immediately; blocked at 10
/// active groups per user.
#[utoipa::path(
    post,
    path = "/groups",
    tag = "groups",
    request_body = CreateGroupRequest,
    responses(
        (status = 201, description = "Group created, the caller its owner", body = GroupResponse),
        (status = 422, description = "`too_many_groups`, or an invalid name (validation code)", body = manage_our_home_shared::dto::auth::ErrorResponse),
        crate::api_docs::SessionErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn create_group(
    State(state): State<AppState>,
    auth: AuthUser,
    Json(body): Json<CreateGroupRequest>,
) -> AppResult<impl IntoResponse> {
    // The id is chosen here rather than by the column default so the
    // transaction can be scoped to the family it creates: under a role that
    // does not bypass RLS, `groups` and `group_members` only accept a new
    // row for the family in `app.group_id` (issue #113). The same scope
    // lets the cap below count the caller's memberships in every family
    // (`group_members_self_read`, 0014) instead of reading back 0.
    let group_id = Uuid::new_v4();
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    let count = sqlx::query_scalar!(
        "SELECT count(*) FROM group_members WHERE user_id = $1",
        auth.user_id
    )
    .fetch_one(&mut *tx)
    .await?
    .unwrap_or(0);

    if count >= MAX_GROUPS_PER_USER {
        return Err(AppError::Unprocessable("too_many_groups".into()));
    }

    let group = sqlx::query!(
        r#"
        INSERT INTO groups (id, name, created_by)
        VALUES ($1, $2, $3)
        RETURNING id, name, accent, school_zone, alsace_moselle
        "#,
        group_id,
        body.name,
        auth.user_id,
    )
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query!(
        r#"
        INSERT INTO group_members (group_id, user_id, role)
        VALUES ($1, $2, 'owner')
        "#,
        group.id,
        auth.user_id,
    )
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok((
        StatusCode::CREATED,
        Json(GroupResponse {
            id: group.id,
            name: group.name,
            accent: group.accent,
            school_zone: group.school_zone,
            alsace_moselle: group.alsace_moselle,
        }),
    ))
}

/// Lists every group the caller belongs to, with the caller's role in each,
/// in one statement — then each group's access policy (#865), which RLS
/// lets through one family at a time.
///
/// The membership filter is written in the query, not left to RLS. Under the
/// role apps/api/README.md prescribes, the policies of 0014 apply the same
/// filter a second time (`app.user_id` alone makes the caller's membership
/// rows and groups readable). But a role that bypasses RLS — the superuser
/// the `e2e` job and infra/docker-compose.yml connected as before #311 —
/// sees every row of both tables. The previous shape read every visible group, then opened
/// one transaction per group to find the caller's role: there it cost a
/// few round trips per group *in the database*, on every authenticated page
/// of apps/web (issue #113).
#[utoipa::path(
    get,
    path = "/groups",
    tag = "groups",
    responses(
        (status = 200, description = "The caller's groups", body = Vec<crate::api_docs::schemas::GroupSummary>),
        crate::api_docs::SessionErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn list_groups(
    State(state): State<AppState>,
    auth: AuthUser,
) -> AppResult<impl IntoResponse> {
    let mut tx = user_scoped_tx(&state.db, auth.user_id).await?;
    let groups = sqlx::query!(
        r#"
        SELECT g.id, g.name, g.accent, g.created_at, gm.role as "role: String",
               gm.ownership_inherited_at, gm.ownership_inherited_reason,
               (gm.role = 'owner' AND gm.ownership_inherited_at IS NOT NULL
                AND gm.ownership_notice_seen_at IS NULL) AS "ownership_notice_pending!"
        FROM group_members gm
        JOIN groups g ON g.id = gm.group_id
        WHERE gm.user_id = $1
        ORDER BY g.created_at
        "#,
        auth.user_id
    )
    .fetch_all(&mut *tx)
    .await?;
    // Each family's thresholds (#865), which apps/web reads to leave out
    // what the caller does not reach. The table's RLS shows one family at a
    // time, so this is two round trips per family the caller belongs to.
    // Nothing bounds that number: `MAX_GROUPS_PER_USER` is checked only by
    // `create_group`, and an accepted invitation adds a family past it.
    let mut policies = Vec::with_capacity(groups.len());
    for group in &groups {
        policies.push(access::policies_of_member_group(&mut tx, group.id).await?);
    }
    tx.commit().await?;

    let out: Vec<_> = groups
        .iter()
        .zip(policies)
        .map(|(group, policies)| {
            json!({
                "group_id": group.id,
                "name": group.name,
                "role": group.role,
                "accent": group.accent,
                "created_at": group.created_at,
                "access_policies": policies,
                // #323: the caller became this group's owner without asking
                // for it and has not acknowledged it yet.
                "ownership_notice": match (
                    group.ownership_notice_pending,
                    group.ownership_inherited_at,
                    &group.ownership_inherited_reason,
                ) {
                    (true, Some(at), Some(reason)) => {
                        json!({ "reason": reason, "inherited_at": at })
                    }
                    _ => serde_json::Value::Null,
                },
            })
        })
        .collect();

    Ok(Json(out))
}

/// Group detail: name plus the members' identities. Membership is checked
/// here, in the query, and not left to RLS (issue #206): under a role that
/// bypasses RLS — the superuser the `e2e` job and infra/docker-compose.yml
/// connected as before #311 — every group is visible, and under the role
/// apps/api/README.md prescribes the policies of 0014 still let the row
/// through, because `scoped_tx` puts the requested group in `app.group_id`.
/// A non-member got 200 with the group name and every member's e-mail.
///
/// The refusal is `NotFound`, the same answer as an id that does not exist,
/// so it does not tell the caller which groups are real. apps/web already
/// renders both as "Groupe introuvable" (`routes/groups/members.rs`).
#[utoipa::path(
    get,
    path = "/groups/{id}",
    tag = "groups",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
    ),
    responses(
        (status = 200, description = "The group, its calendar settings and its members", body = crate::api_docs::schemas::GroupDetail),
        (status = 404, description = "`not_found`: no such group, or the caller is not a member", body = manage_our_home_shared::dto::auth::ErrorResponse),
        crate::api_docs::SessionErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn get_group(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
) -> AppResult<impl IntoResponse> {
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    let group = sqlx::query!(
        r#"
        SELECT g.id, g.name, g.school_zone, g.alsace_moselle
        FROM groups g
        JOIN group_members gm ON gm.group_id = g.id AND gm.user_id = $2
        WHERE g.id = $1
        "#,
        group_id,
        auth.user_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;

    // Enrich members with identity (display_name + email) via a JOIN on
    // `users` (no RLS on `users`). Same-family email exposure is acceptable
    // per the epic spec — members already share a household.
    // `has_avatar` (#468): whether apps/web shows the member's photo, served
    // by `avatar::get_member_avatar`, in place of their initial. The key
    // itself stays here.
    let members = sqlx::query!(
        r#"
        SELECT gm.user_id, gm.role as "role: String", u.display_name, u.email,
               (u.avatar_key IS NOT NULL) AS "has_avatar!"
        FROM group_members gm
        JOIN users u ON u.id = gm.user_id
        WHERE gm.group_id = $1
        "#,
        group_id
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(json!({
        "id": group.id,
        "name": group.name,
        // #561: the family's calendar settings, read by every member.
        "school_zone": group.school_zone,
        "alsace_moselle": group.alsace_moselle,
        "members": members.iter().map(|m| json!({
            "user_id": m.user_id,
            "role": m.role,
            "display_name": m.display_name,
            "email": m.email,
            "has_avatar": m.has_avatar,
        })).collect::<Vec<_>>(),
    })))
}

/// `GET /groups/:id/members/:user_id` — one member's profile (#466): display
/// name, role in the group, arrival date. No e-mail, arbitrated in the
/// issue: apps/web links this from every name on the messagerie and the
/// agenda, not only from the member list.
///
/// One statement checks both memberships: the caller's (`me`) and the
/// target's (`gm`), in the same `:id`. Sharing another group with the target
/// is not enough. As in `get_group`, both checks are written in the query.
/// The caller's is the one that holds: `scoped_tx` puts `:id` in
/// `app.group_id`, so the policies of 0014 make the whole group readable to
/// a caller outside it. The target's is defence in depth: under the role
/// apps/api/README.md prescribes, RLS already hides a membership row of
/// another group, but a connection that bypassed RLS would not. Every refusal
/// is `NotFound`, the answer to an unknown id, so the response never tells
/// the caller who belongs to which group.
#[utoipa::path(
    get,
    path = "/groups/{id}/members/{user_id}",
    tag = "groups",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
        ("user_id" = uuid::Uuid, Path, description = "Member's user id"),
    ),
    responses(
        (status = 200, description = "A member's profile", body = GroupMemberProfile),
        (status = 404, description = "`not_found`: not a member, or the caller is not a member", body = manage_our_home_shared::dto::auth::ErrorResponse),
        crate::api_docs::SessionErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn get_member(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((group_id, user_id)): Path<(Uuid, Uuid)>,
) -> AppResult<impl IntoResponse> {
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    let member = sqlx::query!(
        r#"
        SELECT gm.user_id, u.display_name, gm.role as "role: String", gm.joined_at,
               (u.avatar_key IS NOT NULL) AS "has_avatar!"
        FROM group_members me
        JOIN group_members gm ON gm.group_id = me.group_id AND gm.user_id = $3
        JOIN users u ON u.id = gm.user_id
        WHERE me.group_id = $1 AND me.user_id = $2
        "#,
        group_id,
        auth.user_id,
        user_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    tx.commit().await?;

    Ok(Json(GroupMemberProfile {
        user_id: member.user_id,
        display_name: member.display_name,
        role: member.role,
        joined_at: member.joined_at,
        has_avatar: member.has_avatar,
    }))
}

/// `POST /groups/:id/ownership-notice/seen` — the caller acknowledges the
/// notice that they became this group's owner without asking for it (#323):
/// 204, and `GET /groups` stops carrying it. Idempotent; a member with no
/// such notice gets the same 204. A non-member gets 403, like every other
/// action on a group it does not belong to.
#[utoipa::path(
    post,
    path = "/groups/{id}/ownership-notice/seen",
    tag = "groups",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
    ),
    responses(
        (status = 204, description = "Notice acknowledged"),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn acknowledge_ownership_notice(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
) -> AppResult<impl IntoResponse> {
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    require_role(&mut tx, group_id, auth.user_id).await?;
    sqlx::query!(
        r#"UPDATE group_members SET ownership_notice_seen_at = now()
           WHERE group_id = $1 AND user_id = $2
             AND ownership_inherited_at IS NOT NULL AND ownership_notice_seen_at IS NULL"#,
        group_id,
        auth.user_id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RenameGroupRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub accent: Option<String>,
    /// #561: `None` when the key is absent (kept), `Some(Value::Null)` when
    /// it is `null` (cleared). Taken as a raw value so that a wrong type is
    /// a 400 `invalid_school_zone` too, not axum's plain-text 422.
    #[serde(default, deserialize_with = "deserialize_some")]
    #[schema(value_type = Option<String>)]
    pub school_zone: Option<serde_json::Value>,
    /// #561: same reason; `null` is kept apart from absence to be refused.
    #[serde(default, deserialize_with = "deserialize_some")]
    #[schema(value_type = bool)]
    pub alsace_moselle: Option<serde_json::Value>,
}

/// Serde's blanket `Option<T>` impl treats an explicit JSON `null` the same
/// as a missing key; this `deserialize_with` only runs when the key is
/// present, so `null` arrives as `Some(Value::Null)` (same pattern as
/// `grocery_list/items.rs`).
fn deserialize_some<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// `PATCH /groups/:id`'s `school_zone` (#561): a `SchoolZone` letter, or
/// `null` for no zone (no school holidays shown). Anything else, a wrong
/// type included, is `invalid_school_zone`.
fn parse_school_zone(value: &serde_json::Value) -> Result<Option<SchoolZone>, &'static str> {
    match value {
        serde_json::Value::Null => Ok(None),
        serde_json::Value::String(text) => SchoolZone::parse(text)
            .map(Some)
            .ok_or("invalid_school_zone"),
        _ => Err("invalid_school_zone"),
    }
}

/// `PATCH /groups/:id`'s `alsace_moselle` (#561): a JSON boolean. `null` is
/// refused like any other non-boolean: the column is `NOT NULL`.
fn parse_alsace_moselle(value: &serde_json::Value) -> Result<bool, &'static str> {
    value.as_bool().ok_or("invalid_alsace_moselle")
}

/// `PATCH /groups/:id`: changes the group's settings, its name, its accent
/// (#537) or both; a setting left out is kept. Admin/owner only (mirrors
/// invitation creation). The name must be non-empty after trimming, same
/// rule as create — enforced here via the trimmed value being persisted —
/// and a body with neither setting is refused the same way (422
/// `name_required`). Before #537 such a body was also a 422, but axum's
/// deserialization rejection (`missing field name`, plain text). The accent
/// must be one of `Accent`'s identifiers (400 `invalid_accent`); the
/// migration's `CHECK` holds the same list.
///
/// #561 adds the calendar settings, under the same bar: `school_zone`, a
/// `SchoolZone` letter or `null` to clear it (400 `invalid_school_zone`
/// otherwise), and `alsace_moselle`, a boolean (400
/// `invalid_alsace_moselle` otherwise, `null` included). Either one alone
/// is a body with a setting.
#[utoipa::path(
    patch,
    path = "/groups/{id}",
    tag = "groups",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
    ),
    request_body = RenameGroupRequest,
    responses(
        (status = 200, description = "Group updated", body = GroupResponse),
        (status = 400, description = "`invalid_accent`, or an invalid school zone", body = manage_our_home_shared::dto::auth::ErrorResponse),
        (status = 422, description = "`name_required`, or an invalid name", body = manage_our_home_shared::dto::auth::ErrorResponse),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn rename_group(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
    Json(body): Json<RenameGroupRequest>,
) -> AppResult<impl IntoResponse> {
    let name = body.name.as_deref().map(str::trim);
    let no_setting = name.is_none()
        && body.accent.is_none()
        && body.school_zone.is_none()
        && body.alsace_moselle.is_none();
    if name.is_some_and(str::is_empty) || no_setting {
        return Err(AppError::Unprocessable("name_required".into()));
    }
    let accent = match body.accent.as_deref() {
        Some(value) => Some(
            Accent::parse(value)
                .ok_or_else(|| AppError::BadRequest("invalid_accent".into()))?
                .as_str(),
        ),
        None => None,
    };
    let bad_request = |code: &'static str| AppError::BadRequest(code.into());
    // `None`: kept; `Some(None)`: cleared.
    let school_zone = body
        .school_zone
        .as_ref()
        .map(parse_school_zone)
        .transpose()
        .map_err(bad_request)?
        .map(|zone| zone.map(SchoolZone::as_str));
    let alsace_moselle = body
        .alsace_moselle
        .as_ref()
        .map(parse_alsace_moselle)
        .transpose()
        .map_err(bad_request)?;

    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    let role = require_role(&mut tx, group_id, auth.user_id).await?;
    if role != "owner" && role != "admin" {
        return Err(AppError::Forbidden);
    }

    // `school_zone` cannot be a `COALESCE`: `NULL` is one of its values, so
    // whether the key was sent travels apart, in `$3`.
    let group = sqlx::query!(
        r#"UPDATE groups SET name = COALESCE($1, name), accent = COALESCE($2, accent),
                  school_zone = CASE WHEN $3 THEN $4 ELSE school_zone END,
                  alsace_moselle = COALESCE($5, alsace_moselle)
           WHERE id = $6 RETURNING id, name, accent, school_zone, alsace_moselle"#,
        name,
        accent,
        school_zone.is_some(),
        school_zone.flatten(),
        alsace_moselle,
        group_id
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(GroupResponse {
        id: group.id,
        name: group.name,
        accent: group.accent,
        school_zone: group.school_zone,
        alsace_moselle: group.alsace_moselle,
    }))
}

/// Shared ownership-swap used by both `leave_group` (owner leaving) and
/// `transfer_ownership`: demotes the current owner to `admin`, promotes the
/// target to `owner`, and writes one `ownership_transferred` audit row. The
/// order matters — the `one_owner_per_group` partial unique index forbids two
/// owners at once, so the old owner is demoted before the new one is
/// promoted. Callers are responsible for verifying roles/membership first.
async fn perform_ownership_transfer(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    group_id: Uuid,
    old_owner_id: Uuid,
    new_owner_id: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        r#"UPDATE group_members SET role = 'admin' WHERE group_id = $1 AND user_id = $2"#,
        group_id,
        old_owner_id
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!(
        r#"UPDATE group_members SET role = 'owner' WHERE group_id = $1 AND user_id = $2"#,
        group_id,
        new_owner_id
    )
    .execute(&mut **tx)
    .await?;
    audit::record(
        tx,
        Some(old_owner_id),
        "ownership_transferred",
        "group",
        &group_id.to_string(),
        json!({ "new_owner_id": new_owner_id }),
    )
    .await?;
    Ok(())
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct TransferOwnershipRequest {
    pub new_owner_id: Uuid,
}

/// Transfers ownership to another existing member. Owner-only (403
/// otherwise). The target must be an existing member (404 if not) and not the
/// caller itself (422). The old owner becomes `admin`, the target becomes
/// `owner`, with one `ownership_transferred` audit row — the same swap as an
/// owner leaving, factored into `perform_ownership_transfer`.
#[utoipa::path(
    post,
    path = "/groups/{id}/transfer-ownership",
    tag = "groups",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
    ),
    request_body = TransferOwnershipRequest,
    responses(
        (status = 200, description = "Ownership transferred"),
        (status = 404, description = "`not_found`: the new owner is not a member", body = manage_our_home_shared::dto::auth::ErrorResponse),
        (status = 422, description = "`cannot_transfer_to_self`", body = manage_our_home_shared::dto::auth::ErrorResponse),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn transfer_ownership(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
    Json(body): Json<TransferOwnershipRequest>,
) -> AppResult<impl IntoResponse> {
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    let role = require_role(&mut tx, group_id, auth.user_id).await?;
    if role != "owner" {
        return Err(AppError::Forbidden);
    }
    if body.new_owner_id == auth.user_id {
        return Err(AppError::Unprocessable("cannot_transfer_to_self".into()));
    }

    let target = sqlx::query_scalar!(
        "SELECT user_id FROM group_members WHERE group_id = $1 AND user_id = $2",
        group_id,
        body.new_owner_id
    )
    .fetch_optional(&mut *tx)
    .await?;
    if target.is_none() {
        return Err(AppError::NotFound);
    }

    perform_ownership_transfer(&mut tx, group_id, auth.user_id, body.new_owner_id).await?;
    tx.commit().await?;
    Ok(StatusCode::OK)
}

/// AC #13: pure role-permission check, shared by `change_role` and
/// `remove_member`. The owner can act on anyone but itself; an admin can
/// only act on standard members; a standard member can act on no one.
pub fn actor_can_act_on(actor_role: &str, target_role: &str) -> bool {
    if target_role == "owner" {
        return false;
    }
    match actor_role {
        "owner" => true,
        "admin" => target_role != "admin",
        _ => false,
    }
}

pub(crate) async fn require_role(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    group_id: Uuid,
    user_id: Uuid,
) -> AppResult<String> {
    let row = sqlx::query!(
        r#"SELECT role as "role: String" FROM group_members WHERE group_id = $1 AND user_id = $2"#,
        group_id,
        user_id
    )
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(AppError::Forbidden)?;
    Ok(row.role)
}

/// Owner-only. Deleting the group also deletes members/invitations
/// (ON DELETE CASCADE) — this is the only sanctioned way to empty a group.
#[utoipa::path(
    delete,
    path = "/groups/{id}",
    tag = "groups",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
    ),
    responses(
        (status = 204, description = "Group deleted (owner only)"),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn delete_group(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
) -> AppResult<impl IntoResponse> {
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    let role = require_role(&mut tx, group_id, auth.user_id).await?;
    if role != "owner" {
        return Err(AppError::Forbidden);
    }

    // `events` cascades from `groups` and `event_attachments` from
    // `events`, so this one call drops every attachment row in the group —
    // and `storage_key` (with `thumbnail_key`, #774) is the only record of
    // which objects each row owned.
    // Collect the keys and drop the objects first, the same order (and for
    // the same reason) as the per-event delete; see `delete_objects`.
    let mut storage_keys = attachments::storage_keys_for_group(&mut tx, group_id).await?;
    // The family's till receipts (#1042) cascade from `groups` too. Under
    // their policy, family isolation only: the owner reads them all.
    storage_keys.extend(
        sqlx::query_scalar!(
            "SELECT storage_key FROM receipts WHERE group_id = $1",
            group_id
        )
        .fetch_all(&mut *tx)
        .await?,
    );
    attachments::delete_objects(&state.storage, &storage_keys).await?;

    sqlx::query!("DELETE FROM groups WHERE id = $1", group_id)
        .execute(&mut *tx)
        .await?;

    audit::record(
        &mut tx,
        Some(auth.user_id),
        "group_deleted",
        "group",
        &group_id.to_string(),
        json!({}),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreateInvitationRequest {
    pub invited_email: Option<String>,
}

/// AC #14: admin/owner only; invitation expires after 7 days and is
/// single-use.
#[utoipa::path(
    post,
    path = "/groups/{id}/invitations",
    tag = "groups",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
    ),
    request_body = CreateInvitationRequest,
    responses(
        (status = 201, description = "Invitation created and emailed", body = crate::api_docs::schemas::InvitationCreated),
        (status = 422, description = "Invalid email (validation code)", body = manage_our_home_shared::dto::auth::ErrorResponse),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn create_invitation(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
    Json(mut body): Json<CreateInvitationRequest>,
) -> AppResult<impl IntoResponse> {
    // Stored as accounts are (#459), so the invitation is found by the
    // export of the account it names whatever capitals either was typed in.
    body.invited_email = body.invited_email.as_deref().map(normalize_email);
    // #572: no account can hold an address outside ASCII, so no invitation
    // names one: 422 `invalid_email`, as at registration.
    if let Some(email) = body.invited_email.as_deref() {
        validate_email_ascii(email).map_err(|code| AppError::Unprocessable(code.into()))?;
    }
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    let role = require_role(&mut tx, group_id, auth.user_id).await?;
    if role != "owner" && role != "admin" {
        return Err(AppError::Forbidden);
    }

    let expires_at = Utc::now() + Duration::days(INVITATION_TTL_DAYS);
    // Only the token's hash is stored (#335): the token goes out in the
    // email and in this response, and nowhere else.
    let token = new_token();
    let invitation_id = sqlx::query_scalar!(
        r#"
        INSERT INTO invitations (group_id, invited_email, created_by, expires_at, token_hash)
        VALUES ($1, $2, $3, $4, $5)
        RETURNING id
        "#,
        group_id,
        body.invited_email,
        auth.user_id,
        expires_at,
        &token.hash()[..],
    )
    .fetch_one(&mut *tx)
    .await?;
    // Read inside the scoped transaction: once it commits, the bare pool
    // carries no `app.group_id`, and under a NOBYPASSRLS role the `groups`
    // policy would hide the row after the invitation is already stored.
    // The inviter's display name goes out with the group's: art. 14 RGPD
    // makes the source of the address part of the notice, and the source is
    // this member (#134). `users` carries no RLS policy, so the same scope
    // reads it.
    let notice = match body.invited_email {
        Some(_) => Some((
            sqlx::query_scalar!("SELECT name FROM groups WHERE id = $1", group_id)
                .fetch_one(&mut *tx)
                .await?,
            sqlx::query_scalar!("SELECT display_name FROM users WHERE id = $1", auth.user_id)
                .fetch_one(&mut *tx)
                .await?,
        )),
        None => None,
    };
    // The invited address may already hold an account (#534): its notification
    // centre says so too. Without the token, which travels by email only —
    // the notification tells, the email's link accepts. Nothing is written
    // for an address with no account, nor for an inviter inviting their own.
    if let (Some(email), Some((group_name, inviter))) = (&body.invited_email, &notice) {
        let invitee = sqlx::query_scalar!(
            r#"SELECT id FROM users
               WHERE email = $1 AND id <> $2
                 AND deactivated_at IS NULL AND deleted_at IS NULL"#,
            email,
            auth.user_id,
        )
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(invitee) = invitee {
            center::insert_for(
                &mut tx,
                &[invitee],
                &center::NewNotification {
                    group_id,
                    event: center::Event::Invitation {
                        inviter,
                        group: group_name,
                    },
                    object_id: Some(invitation_id),
                    actor_id: Some(auth.user_id),
                    dedup_key: None,
                },
            )
            .await?;
        }
    }
    tx.commit().await?;

    // Absolute, in the email as in the response (#462): the link is shared
    // with someone who has no tab open on this service to resolve a
    // relative path against.
    let link = format!(
        "{}/groups/invitations/{}/accept",
        state.frontend_base_url,
        token.value()
    );
    if let (Some(email), Some((group_name, inviter_display_name))) = (&body.invited_email, notice) {
        // Absolute: the reader has no session, and no browser tab open on
        // this service, to resolve a relative path against.
        let privacy_policy_url = format!("{}/privacy-policy", state.frontend_base_url);
        if let Err(e) = state
            .email
            .send_html(
                email,
                "Invitation à rejoindre un groupe",
                crate::email::EmailSender::invitation_email(
                    &link,
                    &group_name,
                    &inviter_display_name,
                    &privacy_policy_url,
                ),
            )
            .await
        {
            tracing::error!(error = ?e, "failed to send invitation email");
        }
    }

    Ok((
        StatusCode::CREATED,
        Json(json!({ "id": invitation_id, "token": token.value(), "accept_url": link })),
    ))
}

/// AC #14: single-use, 7-day expiry. Accepting deletes the invitation, so
/// re-use returns 404 (#138); 410 Gone is left for an expired one.
#[utoipa::path(
    post,
    path = "/groups/invitations/{token}/accept",
    tag = "groups",
    params(
        ("token" = String, Path, description = "Invitation token, from the invitation link"),
    ),
    responses(
        (status = 200, description = "Joined the group", body = crate::api_docs::schemas::InvitationAccepted),
        (status = 404, description = "`not_found`: unknown token", body = manage_our_home_shared::dto::auth::ErrorResponse),
        (status = 410, description = "`gone`: expired or already used invitation", body = manage_our_home_shared::dto::auth::ErrorResponse),
        crate::api_docs::SessionErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn accept_invitation(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(token): Path<String>,
) -> AppResult<impl IntoResponse> {
    // Looked up by its hash (#335): a malformed token is unknown without a
    // query.
    let token_hash = token_hash(&token).ok_or(AppError::NotFound)?;
    let mut lookup_tx = token_scoped_tx(&state.db, &token_hash).await?;
    let group_id = sqlx::query_scalar!(
        "SELECT group_id FROM invitations WHERE token_hash = $1",
        &token_hash[..]
    )
    .fetch_optional(&mut *lookup_tx)
    .await?
    .ok_or(AppError::NotFound)?;
    lookup_tx.commit().await?;

    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    let invitation = sqlx::query!(
        r#"
        SELECT id, expires_at
        FROM invitations
        WHERE token_hash = $1
        FOR UPDATE
        "#,
        &token_hash[..]
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;

    if invitation.expires_at < Utc::now() {
        return Err(AppError::Gone);
    }

    // Deleted at acceptance rather than marked consumed (#138): the row
    // carries the invited address, which has no use once the person is a
    // member. A second use finds no row and answers 404.
    sqlx::query!(
        "DELETE FROM invitations WHERE token_hash = $1",
        &token_hash[..]
    )
    .execute(&mut *tx)
    .await?;

    sqlx::query!(
        r#"
        INSERT INTO group_members (group_id, user_id, role)
        VALUES ($1, $2, 'standard')
        ON CONFLICT (group_id, user_id) DO NOTHING
        "#,
        group_id,
        auth.user_id,
    )
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Json(json!({ "group_id": group_id })))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ChangeRoleRequest {
    pub role: String,
}

/// AC #13: only the owner may touch another admin or the owner role
/// itself; an admin may only act on standard members. Enforced here, not
/// just documented, and covered by a test per role pair.
#[utoipa::path(
    post,
    path = "/groups/{id}/members/{user_id}/role",
    tag = "groups",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
        ("user_id" = uuid::Uuid, Path, description = "Member's user id"),
    ),
    request_body = ChangeRoleRequest,
    responses(
        (status = 200, description = "Role changed"),
        (status = 400, description = "`invalid_role`", body = manage_our_home_shared::dto::auth::ErrorResponse),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn change_role(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((group_id, target_user_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<ChangeRoleRequest>,
) -> AppResult<impl IntoResponse> {
    if body.role != "admin" && body.role != "standard" {
        return Err(AppError::BadRequest("invalid_role".into()));
    }

    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    let actor_role = require_role(&mut tx, group_id, auth.user_id).await?;
    let target_role = require_role(&mut tx, group_id, target_user_id).await?;

    if !actor_can_act_on(&actor_role, &target_role) {
        return Err(AppError::Forbidden);
    }

    sqlx::query!(
        r#"
        UPDATE group_members SET role = ($1::text)::group_role
        WHERE group_id = $2 AND user_id = $3
        "#,
        body.role,
        group_id,
        target_user_id,
    )
    .execute(&mut *tx)
    .await?;

    audit::record(
        &mut tx,
        Some(auth.user_id),
        "role_change",
        "group_member",
        &target_user_id.to_string(),
        json!({ "group_id": group_id, "new_role": body.role }),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::OK)
}

/// AC #13: admin/owner removes a standard; owner removes an admin. Nobody
/// removes the owner via this endpoint (must transfer ownership + leave,
/// or delete the group).
#[utoipa::path(
    delete,
    path = "/groups/{id}/members/{user_id}",
    tag = "groups",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
        ("user_id" = uuid::Uuid, Path, description = "Member's user id"),
    ),
    responses(
        (status = 204, description = "Member removed"),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn remove_member(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((group_id, target_user_id)): Path<(Uuid, Uuid)>,
) -> AppResult<impl IntoResponse> {
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    let actor_role = require_role(&mut tx, group_id, auth.user_id).await?;
    let target_role = require_role(&mut tx, group_id, target_user_id).await?;

    if !actor_can_act_on(&actor_role, &target_role) {
        return Err(AppError::Forbidden);
    }

    sqlx::query!(
        "DELETE FROM group_members WHERE group_id = $1 AND user_id = $2",
        group_id,
        target_user_id
    )
    .execute(&mut *tx)
    .await?;
    unpublish_departed(&mut tx, group_id).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, Default, utoipa::ToSchema)]
pub struct LeaveGroupRequest {
    pub new_owner_id: Option<Uuid>,
}

/// AC #11, #12: an owner leaving must supply `new_owner_id` (422
/// otherwise). AC #12: the last remaining member must delete the group
/// instead (409).
#[utoipa::path(
    post,
    path = "/groups/{id}/leave",
    tag = "groups",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
    ),
    request_body = LeaveGroupRequest,
    responses(
        (status = 200, description = "Left the group"),
        (status = 409, description = "`last_member_must_delete_group`", body = manage_our_home_shared::dto::auth::ErrorResponse),
        (status = 422, description = "`new_owner_id_required`: the owner must name a successor", body = manage_our_home_shared::dto::auth::ErrorResponse),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn leave_group(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
    Json(body): Json<LeaveGroupRequest>,
) -> AppResult<impl IntoResponse> {
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    let role = require_role(&mut tx, group_id, auth.user_id).await?;

    let member_count = sqlx::query_scalar!(
        "SELECT count(*) FROM group_members WHERE group_id = $1",
        group_id
    )
    .fetch_one(&mut *tx)
    .await?
    .unwrap_or(0);

    if member_count <= 1 {
        return Err(AppError::Conflict("last_member_must_delete_group".into()));
    }

    if role == "owner" {
        let new_owner_id = body
            .new_owner_id
            .ok_or_else(|| AppError::Unprocessable("new_owner_id_required".into()))?;
        if new_owner_id == auth.user_id {
            return Err(AppError::Unprocessable("new_owner_id_required".into()));
        }
        require_role(&mut tx, group_id, new_owner_id).await?;

        perform_ownership_transfer(&mut tx, group_id, auth.user_id, new_owner_id).await?;
    }

    sqlx::query!(
        "DELETE FROM group_members WHERE group_id = $1 AND user_id = $2",
        group_id,
        auth.user_id
    )
    .execute(&mut *tx)
    .await?;
    unpublish_departed(&mut tx, group_id).await?;

    tx.commit().await?;
    Ok(StatusCode::OK)
}

/// Withdraws from the shared library what the member who just left the
/// family, or was removed from it, published from its recipes, those
/// deleted since included (user's decision of 2026-11-20, #908): the
/// families' copies stay, the quota is freed. Called once the membership is deleted, in the same transaction;
/// the function of 0068 takes whatever no current member stands behind.
async fn unpublish_departed(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    group_id: Uuid,
) -> AppResult<()> {
    sqlx::query_scalar!(
        r#"SELECT group_library_unpublish_departed($1) AS "n!""#,
        group_id
    )
    .fetch_one(&mut **tx)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::actor_can_act_on;

    #[test]
    fn owner_can_act_on_admin_and_standard() {
        assert!(actor_can_act_on("owner", "admin"));
        assert!(actor_can_act_on("owner", "standard"));
    }

    #[test]
    fn owner_cannot_act_on_owner() {
        assert!(!actor_can_act_on("owner", "owner"));
    }

    #[test]
    fn admin_can_act_on_standard_only() {
        assert!(actor_can_act_on("admin", "standard"));
        assert!(!actor_can_act_on("admin", "admin"));
        assert!(!actor_can_act_on("admin", "owner"));
    }

    #[test]
    fn standard_cannot_act_on_anyone() {
        assert!(!actor_can_act_on("standard", "standard"));
        assert!(!actor_can_act_on("standard", "admin"));
        assert!(!actor_can_act_on("standard", "owner"));
    }

    // -- calendar settings (#561) ---------------------------------------------

    use super::{parse_alsace_moselle, parse_school_zone};
    use manage_our_home_shared::validation::groups::SchoolZone;
    use serde_json::json;

    #[test]
    fn a_school_zone_is_one_of_the_three_letters() {
        assert_eq!(parse_school_zone(&json!("A")), Ok(Some(SchoolZone::A)));
        assert_eq!(parse_school_zone(&json!("B")), Ok(Some(SchoolZone::B)));
        assert_eq!(parse_school_zone(&json!("C")), Ok(Some(SchoolZone::C)));
    }

    /// `null` is a value of its own: the family shows no school holidays.
    #[test]
    fn a_null_school_zone_clears_it() {
        assert_eq!(parse_school_zone(&json!(null)), Ok(None));
    }

    #[test]
    fn anything_else_is_an_invalid_school_zone() {
        for value in [
            json!("D"),
            json!("b"),
            json!(""),
            json!("zone B"),
            json!(2),
            json!(true),
            json!(["B"]),
            json!({"zone": "B"}),
        ] {
            assert_eq!(
                parse_school_zone(&value),
                Err("invalid_school_zone"),
                "{value}"
            );
        }
    }

    #[test]
    fn alsace_moselle_is_a_boolean() {
        assert_eq!(parse_alsace_moselle(&json!(true)), Ok(true));
        assert_eq!(parse_alsace_moselle(&json!(false)), Ok(false));
    }

    /// The column is `NOT NULL`: `null` does not clear it, it is refused.
    #[test]
    fn anything_else_is_an_invalid_alsace_moselle() {
        for value in [
            json!(null),
            json!("true"),
            json!("oui"),
            json!(1),
            json!(0),
            json!([true]),
        ] {
            assert_eq!(
                parse_alsace_moselle(&value),
                Err("invalid_alsace_moselle"),
                "{value}"
            );
        }
    }
}
