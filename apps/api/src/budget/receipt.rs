//! The till receipt an expense was imported from (#1045), kept as the
//! proof of its expenses (arbitrage of 2026-11-28): what it is
//! (`GET …/budget-entries/{entry_id}/receipt`) and its file
//! (`GET …/budget-entries/{entry_id}/receipt/content`).
//!
//! Reached through an expense, under the budget's own bar
//! (`require_budget_access`): a non-member is refused 403, a member under
//! the family's threshold gets the 404 of an unknown expense, and so does an
//! expense without a receipt. The receipt's uploader has no say of their
//! own: the file is the family's budget's, as its expenses are.
//!
//! The last expense of a receipt deleted takes the receipt with it, row and
//! file (`entries::delete_budget_entry`).

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::Response;
use axum::Json;
use manage_our_home_shared::dto::budget::{EntryReceiptResponse, ReceiptExpense};
use manage_our_home_shared::validation::budget::receipt_filename;
use uuid::Uuid;

use crate::agenda::attachments::{content_disposition, private_file_headers};
use crate::auth::session::{scoped_tx, AuthUser};
use crate::budget::require_budget_access;
use crate::error::{AppError, AppResult};
use crate::storage::is_missing_object;
use crate::AppState;

/// The receipt of an expense of the family, as stored. The day it is named
/// after is the one read on it, or the expense's own when none was: the
/// import dated the expense that day (`receipts::import`).
struct StoredReceipt {
    id: Uuid,
    storage_key: String,
    mime_type: String,
    size_bytes: i64,
    store_name: Option<String>,
    purchased_on: Option<chrono::NaiveDate>,
    spent_at: chrono::NaiveDate,
}

impl StoredReceipt {
    fn filename(&self) -> String {
        receipt_filename(self.purchased_on.unwrap_or(self.spent_at), &self.mime_type)
    }
}

/// The receipt of `entry_id`, or the 404 of an expense without one.
async fn entry_receipt(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    group_id: Uuid,
    entry_id: Uuid,
) -> AppResult<StoredReceipt> {
    sqlx::query_as!(
        StoredReceipt,
        r#"SELECT r.id, r.storage_key, r.mime_type, r.size_bytes, r.store_name, r.purchased_on,
                  e.spent_at
           FROM budget_entries e
           JOIN receipts r ON r.id = e.receipt_id AND r.group_id = e.group_id
           WHERE e.id = $1 AND e.group_id = $2"#,
        entry_id,
        group_id,
    )
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(AppError::NotFound)
}

/// The till receipt an expense was imported from: the store and the day
/// read on it, its type, the name and the path its file is served under,
/// and every expense it gave that is still there — this one included, by
/// name.
#[utoipa::path(
    get,
    path = "/groups/{id}/budget-entries/{entry_id}/receipt",
    tag = "budget",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
        ("entry_id" = uuid::Uuid, Path, description = "Budget entry id"),
    ),
    responses(
        (status = 200, description = "The expense's receipt", body = EntryReceiptResponse),
        (status = 404, description = "`not_found`: no such expense, an expense without a receipt, or a role without access to the budget", body = manage_our_home_shared::dto::auth::ErrorResponse),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn get_entry_receipt(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((group_id, entry_id)): Path<(Uuid, Uuid)>,
) -> AppResult<Json<EntryReceiptResponse>> {
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    require_budget_access(&mut tx, group_id, auth.user_id).await?;
    let receipt = entry_receipt(&mut tx, group_id, entry_id).await?;
    let entries = sqlx::query!(
        r#"SELECT id, name, amount_cents FROM budget_entries
           WHERE receipt_id = $1 AND group_id = $2
           ORDER BY lower(name), id"#,
        receipt.id,
        group_id,
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(Json(EntryReceiptResponse {
        id: receipt.id,
        filename: receipt.filename(),
        content_url: format!("/groups/{group_id}/budget-entries/{entry_id}/receipt/content"),
        store_name: receipt.store_name,
        purchased_on: receipt.purchased_on,
        mime_type: receipt.mime_type,
        entries: entries
            .into_iter()
            .map(|e| ReceiptExpense {
                id: e.id,
                name: e.name,
                amount: e.amount_cents as f64 / 100.0,
            })
            .collect(),
    }))
}

/// The receipt's file, served by the API itself as an attachment's is
/// (`agenda::attachments::attachment_content`): the storage is reachable
/// by no browser, and the pages' CSP takes no image from it. Streamed, of
/// its stored type, shown in the page (`inline`) under its name; a PDF is
/// sandboxed.
#[utoipa::path(
    get,
    path = "/groups/{id}/budget-entries/{entry_id}/receipt/content",
    tag = "budget",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
        ("entry_id" = uuid::Uuid, Path, description = "Budget entry id"),
    ),
    responses(
        (status = 200, description = "The receipt's file, of its stored type", body = Vec<u8>, content_type = "application/octet-stream"),
        (status = 404, description = "`not_found`: no such expense, an expense without a receipt, or a role without access to the budget", body = manage_our_home_shared::dto::auth::ErrorResponse),
        (status = 410, description = "`gone`: the receipt's file is no longer in the storage", body = manage_our_home_shared::dto::auth::ErrorResponse),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn entry_receipt_content(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((group_id, entry_id)): Path<(Uuid, Uuid)>,
) -> AppResult<Response> {
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    require_budget_access(&mut tx, group_id, auth.user_id).await?;
    let receipt = entry_receipt(&mut tx, group_id, entry_id).await?;
    tx.commit().await?;

    // An object gone from the storage is told from a storage that does not
    // answer (#1069): apps/web says « Fichier indisponible » either way, but
    // only the second is worth trying again.
    let stream = state
        .storage
        .get_object_stream(&receipt.storage_key, None)
        .await
        .map_err(|e| {
            if is_missing_object(&e) {
                tracing::warn!(receipt = %receipt.id, "receipt object missing from storage");
                AppError::Gone
            } else {
                AppError::Internal(e)
            }
        })?;
    let mut builder = private_file_headers(Response::builder())
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, &receipt.mime_type)
        .header(header::CONTENT_LENGTH, receipt.size_bytes)
        .header(
            header::CONTENT_DISPOSITION,
            content_disposition(&receipt.filename(), false),
        );
    if receipt.mime_type == "application/pdf" {
        builder = builder.header(header::CONTENT_SECURITY_POLICY, "sandbox");
    }
    let body = Body::from_stream(futures::stream::unfold(stream, |mut stream| async move {
        stream.next().await.map(|chunk| (chunk, stream))
    }));
    builder.body(body).map_err(|e| AppError::Internal(e.into()))
}
