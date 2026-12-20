//! `POST /groups/{id}/receipts` (#1040): a till receipt uploaded, read and
//! proposed as stock lines, the way the reception proposes the checked
//! groceries (`stocks::reception`): each article merges into a stock line of
//! the same name and unit, or makes one of its own, and the member reviews
//! the proposal before anything is written to the stock or the budget —
//! nothing is written to either here.
//!
//! In that order, so that a refused upload costs as little as it can:
//!
//! 1. membership (403 before a byte of the body is read); the permissions
//!    of the stock creation, any member, as the reception;
//! 2. a reading already going in the process (503, `Retry-After`) — a hint
//!    only, the permit is taken at 6;
//! 3. an upload permit (`AppState::upload_gate`, #219, 503);
//! 4. the member's budget, [`RATE`] (429), counted in `rate_limit_log`
//!    across replicas (#428);
//! 5. the body, read up to `ocr::MAX_FILE_BYTES`, the attachments' cap
//!    (413 past it), then its type by its bytes (400 if not a PNG, JPEG,
//!    WebP or PDF);
//! 6. the process's one reading permit (`ocr::Reading`, 503 and
//!    `Retry-After` when held — arbitrages of 2026-11-28);
//! 7. the reading, the parse and the recognition; a file that gives no text
//!    is refused (422) and nothing is stored;
//! 8. one transaction: the `receipts` row (`imported_at` NULL) with the
//!    store and the date read, the object, the stock lines the proposal is
//!    planned against, and the family's links, which give each line the
//!    type its review proposes (#1136).
//!
//! The text read is never logged nor returned whole: only what the parse
//! drew from it — the articles' labels as it cut them, the store, the date
//! and the total — and how many lines it could not read, not those lines.

use std::collections::HashMap;
use std::time::Duration;

use axum::extract::{Multipart, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::Json;
use chrono::NaiveDate;
use manage_our_home_shared::dto::stocks::ScannedType;
use manage_our_home_shared::validation::stocks::ReceptionMode;
use serde::Serialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::auth::session::{scoped_tx, AuthUser};
use crate::auth::throttle::Pseudonyms;
use crate::error::{AppError, AppResult};
use crate::groups::require_role;
use crate::rate_limit::{SlidingLimiter, SlidingWindow};
use crate::receipts::analysis::{entry_name, entry_quantity};
use crate::receipts::ocr::{self, ExtractError, Reading};
use crate::receipts::parse::parse_receipt;
use crate::receipts::recognise::{recognise, Confidence};
use crate::recipes::taxonomy::{taxonomy, TagId, Taxonomy};
use crate::stocks::ingredient_links::{family_links, guessed_type, link_key};
use crate::stocks::items::{today, StockItemResponse, StockItemRow};
use crate::stocks::reception::{candidates, in_scanned_unit, plan, Line, Target};
use crate::stocks::scan::scanned_type;
use crate::AppState;

/// `rate_limit_log.kind` of the readings.
pub const KIND: &str = "receipt_upload";

/// Readings one member may start per `RATE_WINDOW` (arbitrage of
/// 2026-11-28).
pub const RATE_LIMIT: usize = 10;

/// The window `RATE_LIMIT` is counted over.
pub const RATE_WINDOW: Duration = Duration::from_secs(60 * 60);

/// At most `RATE_LIMIT` readings per member per `RATE_WINDOW`, sliding.
pub const RATE: SlidingWindow = SlidingWindow {
    limit: RATE_LIMIT,
    window: RATE_WINDOW,
};

/// [`RATE`], counted per member in `rate_limit_log` (#428): every replica
/// counts against the same budget. The member's id is stored as a keyed
/// pseudonym.
#[derive(Debug, Clone)]
pub struct ReceiptThrottle(SlidingLimiter);

impl ReceiptThrottle {
    /// `db` is the limits' own pool (`rate_limit::POOL_SIZE`), not the
    /// handlers'.
    pub fn new(db: PgPool, pseudonyms: Pseudonyms) -> Self {
        Self(SlidingLimiter::new(db, pseudonyms, KIND, RATE))
    }

    /// Whether `user` may start a reading now; counted when they may.
    pub async fn admit(&self, user: Uuid) -> Result<bool, sqlx::Error> {
        self.0.admit(user.as_bytes()).await
    }
}

/// How a category was found, as `recognise` says it:
///
/// - `exact`: the label, without its quantity, is a name of the taxonomy as
///   printed;
/// - `alias`: it is one once the ticket's abbreviations are spelled out
///   (`data/receipt-abbreviations-fr.tsv`: `ECR` is « écrémé ») — not an
///   alias of the taxonomy;
/// - `approximate`: its leading words are one, its trailing words (a brand)
///   left out;
/// - `suggestion`: its words hold, in any order, every word of a name of
///   two words or more (#1138): a suggestion, to be confirmed;
/// - `none`: no category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptConfidence {
    Exact,
    Alias,
    Approximate,
    Suggestion,
    None,
}

impl From<Confidence> for ReceiptConfidence {
    fn from(confidence: Confidence) -> Self {
        match confidence {
            Confidence::Exact => ReceiptConfidence::Exact,
            Confidence::Alias => ReceiptConfidence::Alias,
            Confidence::Approximate => ReceiptConfidence::Approximate,
            Confidence::Suggestion => ReceiptConfidence::Suggestion,
            Confidence::None => ReceiptConfidence::None,
        }
    }
}

/// One article of the ticket, as proposed to the stock.
#[derive(Serialize, utoipa::ToSchema)]
pub struct ReceiptLineResponse {
    /// The name as the ticket printed it, without the count that may open
    /// it.
    pub label: String,
    /// The name proposed for the stock line: abbreviations spelled out,
    /// without the quantity the label prints.
    pub name: String,
    /// The Open Food Facts category (`en:milks`), when the label names one.
    pub category: Option<String>,
    /// That category's French name.
    pub category_label: Option<String>,
    pub confidence: ReceiptConfidence,
    /// What enters the stock: the weight the ticket gives, else the size
    /// the label prints times the count, else the count.
    pub quantity: f64,
    pub unit: String,
    /// What the line cost, less the discounts printed under it, in cents.
    pub price_cents: i64,
    /// `merge` into a stock line of the same name and unit, or `new`, as
    /// the reception proposes it.
    pub mode: ReceptionMode,
    /// The stock line a `merge` adds to; `null` for `new`, and for a merge
    /// into the line an earlier article of the same ticket creates.
    pub stock_item: Option<StockItemResponse>,
    /// The article's type the review proposes (#1136), as the scan proposes
    /// one (#1135): the family's link for `name` (`non-food` included),
    /// else `category`, when the taxonomy names it in French — a
    /// `suggestion` marked as one (`guess`, #1138) —, else, with no
    /// category, `non-food` by default (`guess`: `non_food`).
    pub item_type: Option<ScannedType>,
    /// `category`, when it gives no type: the taxonomy names it in no
    /// French, and no link gives one. The review says it found no
    /// equivalent.
    pub unmatched_category: Option<String>,
}

/// The type a line of the ticket proposes (#1136), `scanned_type`'s answer
/// for the line's `name`, by `links` (key → link, `family_links`), and the
/// category recognised, as sure as `confidence` says: a suggestion is
/// proposed as one, and no category at all proposes « Non alimentaire »
/// (#1138, `guessed_type`).
pub(crate) fn line_type(
    taxonomy: &Taxonomy,
    links: &HashMap<String, String>,
    name: &str,
    category: Option<TagId>,
    confidence: Confidence,
) -> (Option<ScannedType>, Option<String>) {
    let categories: Vec<String> = category
        .map(|tag| vec![taxonomy.id(tag).to_string()])
        .unwrap_or_default();
    match scanned_type(
        taxonomy,
        links.get(&link_key(name)).map(String::as_str),
        &categories,
    ) {
        (Some(proposed), _) if !proposed.from_link => (
            Some(guessed_type(taxonomy, category, confidence, None)),
            None,
        ),
        (None, None) => (
            Some(guessed_type(taxonomy, None, Confidence::None, None)),
            None,
        ),
        other => other,
    }
}

/// `POST /groups/{id}/receipts` response.
#[derive(Serialize, utoipa::ToSchema)]
pub struct ReceiptAnalysisResponse {
    /// The `receipts` row stored, not imported yet.
    pub receipt_id: Uuid,
    /// The store, as the ticket's header names it.
    pub store: Option<String>,
    pub purchased_on: Option<NaiveDate>,
    /// The total the ticket prints, in cents.
    pub total_cents: Option<i64>,
    /// The total less the sum of the lines' prices and of the discounts off
    /// the whole ticket (`REMISE CARTE`, which are no line), in cents, when
    /// they differ; `null` when they agree or no total was read.
    pub total_mismatch: Option<i64>,
    /// How many lines of articles could not be read whole.
    pub unreadable_lines: usize,
    /// Those lines, as printed, cut to 200 characters (#1103).
    pub unreadable: Vec<String>,
    /// The discounts off the whole ticket (`REMISE CARTE`), in cents,
    /// negative or 0: no line, they come off the expenses an import to the
    /// budget writes (#1103).
    pub ticket_discount_cents: i64,
    pub lines: Vec<ReceiptLineResponse>,
}

/// The answer to a file the reading refused or could not read.
fn refusal(error: ExtractError) -> AppError {
    match error {
        ExtractError::TooLarge => AppError::PayloadTooLarge(error.code()),
        ExtractError::UnsupportedType => AppError::BadRequest(error.code().into()),
        ExtractError::Unreadable
        | ExtractError::ImageTooLarge
        | ExtractError::TooManyPages
        | ExtractError::Encrypted
        | ExtractError::TimedOut => AppError::Unprocessable(error.code().into()),
        ExtractError::Busy => busy(),
        ExtractError::EngineUnavailable => {
            tracing::error!("receipt reader unavailable");
            AppError::Unavailable {
                code: error.code(),
                retry_after_secs: None,
            }
        }
    }
}

/// 503 `ocr_busy`: another reading goes in the process. The longest it can
/// last is `ocr::TIME_BUDGET`.
fn busy() -> AppError {
    AppError::Unavailable {
        code: ExtractError::Busy.code(),
        retry_after_secs: Some(ocr::TIME_BUDGET.as_secs()),
    }
}

/// A body cut by the route's limit is a file too large; any other failure
/// of the multipart reader is a malformed body.
fn multipart_error(e: axum::extract::multipart::MultipartError) -> AppError {
    if e.status() == StatusCode::PAYLOAD_TOO_LARGE {
        refusal(ExtractError::TooLarge)
    } else {
        AppError::BadRequest("invalid_multipart".into())
    }
}

/// The body length the client declares, to size the file buffer, at most
/// the cap.
fn declared_length(headers: &HeaderMap) -> usize {
    headers
        .get(axum::http::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(ocr::MAX_FILE_BYTES)
        .min(ocr::MAX_FILE_BYTES)
}

/// Reads a till receipt and proposes its articles as stock lines. See the
/// module comment for the order of the checks.
#[utoipa::path(
    post,
    path = "/groups/{id}/receipts",
    tag = "receipts",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
    ),
    request_body(content = inline(crate::api_docs::schemas::FileUpload), content_type = "multipart/form-data", description = "One `file` field: a PNG, JPEG or WebP picture or a PDF of the ticket, 20 MiB at most"),
    responses(
        (status = 201, description = "Receipt stored, not imported yet; its articles proposed as stock lines. Nothing written to the stock or the budget", body = ReceiptAnalysisResponse),
        (status = 400, description = "`unsupported_file_type` (not a PNG, JPEG, WebP or PDF by its bytes), `invalid_multipart`, `missing_file` or `multiple_files`", body = manage_our_home_shared::dto::auth::ErrorResponse),
        (status = 413, description = "`file_too_large`: past the attachments' cap, 20 MiB", body = manage_our_home_shared::dto::auth::ErrorResponse),
        (status = 422, description = "No text read: `unreadable_file`, `image_too_large`, `too_many_pages`, `encrypted_pdf` or `ocr_timed_out`. Nothing stored", body = manage_our_home_shared::dto::auth::ErrorResponse),
        (status = 429, description = "`too_many_attempts`: 10 receipts an hour per member", body = manage_our_home_shared::dto::auth::ErrorResponse),
        (status = 503, description = "`ocr_busy`: a receipt is being read, one at a time per server, `Retry-After` says when to retry; `uploads_busy`: too many uploads at once, `Retry-After` as well; `ocr_unavailable`: the readers are missing", body = manage_our_home_shared::dto::auth::ErrorResponse),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn upload_receipt(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> AppResult<impl IntoResponse> {
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    require_role(&mut tx, group_id, auth.user_id).await?;
    tx.commit().await?;

    // Before the budget: a member turned away because another reading
    // goes does not spend a reading of theirs.
    if ocr::is_busy() {
        return Err(busy());
    }
    let _upload_permit = state
        .upload_gate
        .try_acquire(auth.user_id)
        .map_err(|busy| {
            tracing::info!(?busy, "receipt upload turned away");
            AppError::UploadsBusy
        })?;
    if !state.receipt_throttle.admit(auth.user_id).await? {
        return Err(AppError::TooManyRequests);
    }

    let mut bytes = None;
    while let Some(mut field) = multipart.next_field().await.map_err(multipart_error)? {
        if field.name() == Some("file") {
            if bytes.is_some() {
                return Err(AppError::BadRequest("multiple_files".into()));
            }
            let mut file = Vec::with_capacity(declared_length(&headers));
            while let Some(chunk) = field.chunk().await.map_err(multipart_error)? {
                if file.len() + chunk.len() > ocr::MAX_FILE_BYTES {
                    return Err(refusal(ExtractError::TooLarge));
                }
                file.extend_from_slice(&chunk);
            }
            bytes = Some(bytes::Bytes::from(file));
        }
    }
    drop(multipart);
    let bytes = bytes.ok_or(AppError::BadRequest("missing_file".into()))?;
    let mime_type =
        ocr::receipt_type(&bytes).ok_or_else(|| refusal(ExtractError::UnsupportedType))?;

    let reading = Reading::try_start().map_err(refusal)?;
    let text = reading
        .extract_text(bytes.clone(), mime_type)
        .await
        .map_err(refusal)?;
    // Up to 1 MiB of text: parsed and recognised off the async workers.
    let (receipt, recognitions) = tokio::task::spawn_blocking(move || {
        let receipt = parse_receipt(&text);
        let recognitions: Vec<_> = receipt
            .items
            .iter()
            .map(|item| recognise(&item.label))
            .collect();
        (receipt, recognitions)
    })
    .await
    .map_err(|e| AppError::Internal(anyhow::anyhow!("receipt analysis panicked: {e}")))?;

    // Row first, object second, commit last, as `upload_attachment`: a
    // storage failure drops the row with the transaction, and an object
    // whose row never lands is the reconciliation pass's (#58).
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    require_role(&mut tx, group_id, auth.user_id).await?;
    let storage_key = format!("receipts/{group_id}/{}", Uuid::new_v4());
    let receipt_id = sqlx::query_scalar!(
        r#"INSERT INTO receipts (group_id, uploaded_by, storage_key, mime_type, size_bytes, store_name, purchased_on)
           VALUES ($1, $2, $3, $4, $5, $6, $7)
           RETURNING id"#,
        group_id,
        auth.user_id,
        storage_key,
        mime_type,
        bytes.len() as i64,
        receipt.store,
        receipt.purchased_on,
    )
    .fetch_one(&mut *tx)
    .await?;
    let stock = sqlx::query_as!(
        StockItemRow,
        r#"SELECT id, group_id, created_by, name, category, quantity, unit, reorder_threshold, expires_on, barcode
           FROM stock_items WHERE group_id = $1"#,
        group_id,
    )
    .fetch_all(&mut *tx)
    .await?;
    let links = family_links(&mut tx, group_id).await?;
    state
        .storage
        .put_object(&storage_key, bytes, mime_type)
        .await
        .map_err(AppError::Internal)?;
    tx.commit().await?;

    // Planned as the reception plans a lot: in the unit of a scanned stock
    // line of the same name, then article by article in ticket order.
    let entered: Vec<Line> = receipt
        .items
        .iter()
        .zip(&recognitions)
        .map(|(item, recognition)| {
            let (quantity, unit) = entry_quantity(item, recognition);
            let line = Line {
                name: entry_name(item, recognition),
                quantity,
                unit,
                expires_on: None,
            };
            in_scanned_unit(&line, &stock)
        })
        .collect();
    let articles: Vec<_> = entered
        .iter()
        .map(|line| (Uuid::new_v4(), line, None))
        .collect();
    let targets = plan(&articles, &candidates(&stock))?;

    let today = today();
    let taxonomy = taxonomy();
    let lines = receipt
        .items
        .into_iter()
        .zip(recognitions)
        .zip(entered)
        .zip(targets)
        .map(|(((item, recognition), line), target)| {
            let (item_type, unmatched_category) = line_type(
                taxonomy,
                &links,
                &line.name,
                recognition.category,
                recognition.confidence,
            );
            ReceiptLineResponse {
                label: item.label,
                name: line.name,
                category: recognition.category.map(|tag| taxonomy.id(tag).to_string()),
                category_label: recognition
                    .category
                    .map(|tag| taxonomy.label(tag).to_string()),
                confidence: recognition.confidence.into(),
                quantity: line.quantity,
                unit: line.unit,
                price_cents: item.price_cents,
                mode: target.mode(),
                stock_item: match target {
                    Target::Stock(id) => stock
                        .iter()
                        .find(|s| s.id == id)
                        .map(|s| StockItemResponse::from_row(s.clone(), today)),
                    Target::New | Target::Lot(_) => None,
                },
                item_type,
                unmatched_category,
            }
        })
        .collect();

    Ok((
        StatusCode::CREATED,
        Json(ReceiptAnalysisResponse {
            receipt_id,
            store: receipt.store,
            purchased_on: receipt.purchased_on,
            total_cents: receipt.total_cents,
            total_mismatch: receipt.total_mismatch,
            unreadable_lines: receipt.unreadable.len(),
            unreadable: receipt.unreadable,
            ticket_discount_cents: receipt.ticket_discount_cents,
            lines,
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::response::IntoResponse;
    use manage_our_home_shared::dto::stocks::TypeGuess;

    fn answer(error: ExtractError) -> (StatusCode, Option<String>) {
        let response = refusal(error).into_response();
        let retry = response
            .headers()
            .get(axum::http::header::RETRY_AFTER)
            .map(|v| v.to_str().unwrap().to_string());
        (response.status(), retry)
    }

    #[test]
    fn a_file_past_the_cap_is_413_and_of_another_type_400() {
        assert_eq!(
            answer(ExtractError::TooLarge).0,
            StatusCode::PAYLOAD_TOO_LARGE
        );
        assert_eq!(
            answer(ExtractError::UnsupportedType).0,
            StatusCode::BAD_REQUEST
        );
    }

    #[test]
    fn a_file_that_gives_no_text_is_422() {
        for error in [
            ExtractError::Unreadable,
            ExtractError::ImageTooLarge,
            ExtractError::TooManyPages,
            ExtractError::Encrypted,
            ExtractError::TimedOut,
        ] {
            assert_eq!(
                answer(error),
                (StatusCode::UNPROCESSABLE_ENTITY, None),
                "{error:?}"
            );
        }
    }

    /// A reading under way: 503, retried once the longest reading is over.
    #[test]
    fn a_busy_reader_is_503_with_retry_after_its_budget() {
        assert_eq!(
            answer(ExtractError::Busy),
            (StatusCode::SERVICE_UNAVAILABLE, Some("20".into()))
        );
        assert_eq!(
            answer(ExtractError::EngineUnavailable),
            (StatusCode::SERVICE_UNAVAILABLE, None)
        );
    }

    #[test]
    fn ten_readings_an_hour_per_member() {
        let t0 = std::time::SystemTime::now();
        let mut log = Vec::new();
        for i in 0..10 {
            assert!(RATE.admit(&mut log, t0 + Duration::from_secs(i)), "{i}");
        }
        assert!(!RATE.admit(&mut log, t0 + Duration::from_secs(59 * 60)));
        assert!(RATE.admit(&mut log, t0 + Duration::from_secs(60 * 60)));
    }

    fn proposed(tag: &str, label: &str, from_link: bool) -> Option<ScannedType> {
        Some(ScannedType {
            tag: tag.into(),
            label: label.into(),
            from_link,
            guess: None,
        })
    }

    /// A line's type (#1136): the family's link for its name first, else
    /// the category recognised when the taxonomy names it in French; a
    /// category named in no French is said to have no equivalent, and no
    /// category is no type.
    #[test]
    fn a_line_proposes_its_name_s_link_else_its_category() {
        let t = taxonomy();
        let milks = t.tag("en:semi-skimmed-milks");
        let mut links = HashMap::new();
        assert_eq!(
            line_type(t, &links, "Lait demi écrémé", milks, Confidence::Alias),
            (
                proposed("en:semi-skimmed-milks", "Laits demi-écrémés", false),
                None
            )
        );
        // The name's link first, `non-food` included…
        links.insert(link_key("lait demi écrémé"), "non-food".to_string());
        assert_eq!(
            line_type(t, &links, "Lait demi écrémé", milks, Confidence::Alias),
            (proposed("non-food", "Non alimentaire", true), None)
        );
        // …unless its category is gone from the taxonomy.
        links.insert(link_key("Lait demi écrémé"), "en:gone".to_string());
        assert_eq!(
            line_type(t, &links, "Lait demi écrémé", milks, Confidence::Alias).0,
            proposed("en:semi-skimmed-milks", "Laits demi-écrémés", false)
        );
        // A link gives a type to a line with no category.
        links.insert(link_key("Truc"), "en:pastas".to_string());
        assert_eq!(
            line_type(t, &links, "Truc", None, Confidence::None),
            (
                proposed("en:pastas", t.label(t.tag("en:pastas").unwrap()), true),
                None
            )
        );
        // No category: « Non alimentaire » by default, to be confirmed
        // (#1138).
        assert_eq!(
            line_type(t, &links, "Machin", None, Confidence::None),
            (
                Some(ScannedType {
                    guess: Some(TypeGuess::NonFood),
                    ..proposed("non-food", "Non alimentaire", false).unwrap()
                }),
                None
            )
        );
        // A suggestion is proposed as one.
        assert_eq!(
            line_type(
                t,
                &links,
                "Car olives vertes",
                t.tag("en:green-olives"),
                Confidence::Suggestion
            )
            .0,
            Some(ScannedType {
                guess: Some(TypeGuess::Suggestion),
                ..proposed("en:green-olives", "Olives vertes", false).unwrap()
            })
        );
        // `en:ales` has no French name.
        assert_eq!(
            line_type(t, &links, "Bière", t.tag("en:ales"), Confidence::Exact),
            (None, Some("en:ales".to_string()))
        );
    }

    #[test]
    fn each_confidence_keeps_its_name_on_the_wire() {
        let wire = |c: Confidence| serde_json::to_value(ReceiptConfidence::from(c)).unwrap();
        assert_eq!(wire(Confidence::Exact), "exact");
        assert_eq!(wire(Confidence::Alias), "alias");
        assert_eq!(wire(Confidence::Approximate), "approximate");
        assert_eq!(wire(Confidence::Suggestion), "suggestion");
        assert_eq!(wire(Confidence::None), "none");
    }
}
