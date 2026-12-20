//! Response shapes of the till receipt import (`apps/api/src/receipts/routes.rs`,
//! #1040), for `apps/web`'s SSR client. Kept field-for-field identical to
//! `apps/api`'s wire structs, as `dto::stocks` mirrors the stocks.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::dto::stocks::{ScannedType, StockItemResponse};
use crate::validation::stocks::ReceptionMode;

/// How the category of an article was found. `alias`: once the ticket's
/// abbreviations are spelled out (`ECR` is « écrémé »), not an alias of
/// the taxonomy. `suggestion` (#1138): the label's words hold, in any
/// order, those of a name of two words or more; to be confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ReceiptConfidence {
    Exact,
    Alias,
    Approximate,
    Suggestion,
    None,
}

/// One article of the ticket, as proposed to the stock. Mirrors
/// `ReceiptLineResponse`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ReceiptLine {
    /// As the ticket printed it.
    pub label: String,
    /// Proposed for the stock line.
    pub name: String,
    /// Open Food Facts category id (`en:milks`).
    #[serde(default)]
    pub category: Option<String>,
    /// That category's French name.
    #[serde(default)]
    pub category_label: Option<String>,
    pub confidence: ReceiptConfidence,
    pub quantity: f64,
    pub unit: String,
    pub price_cents: i64,
    pub mode: ReceptionMode,
    /// The stock line a `merge` adds to; `None` for `new`, and for a merge
    /// into the line an earlier article of the ticket creates.
    #[serde(default)]
    pub stock_item: Option<StockItemResponse>,
    /// The type the review proposes (#1136): the family's link for `name`,
    /// else `category` when the taxonomy names it in French (`guess` is
    /// `suggestion` for a `Suggestion`, absent otherwise); with no
    /// `category`, `non-food` (« Non alimentaire », #1138), `guess`
    /// `non_food`. `None` when `category` has no French name.
    #[serde(default)]
    pub item_type: Option<ScannedType>,
    /// `category`, when it gives no type: no French name, no link.
    #[serde(default)]
    pub unmatched_category: Option<String>,
}

/// `POST /groups/:id/receipts` response. Mirrors `ReceiptAnalysisResponse`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ReceiptAnalysis {
    pub receipt_id: Uuid,
    #[serde(default)]
    pub store: Option<String>,
    #[serde(default)]
    pub purchased_on: Option<NaiveDate>,
    #[serde(default)]
    pub total_cents: Option<i64>,
    /// The total less the sum of the lines and of the discounts off the
    /// whole ticket, in cents, when they differ.
    #[serde(default)]
    pub total_mismatch: Option<i64>,
    /// Lines of articles the reading could not read whole.
    pub unreadable_lines: usize,
    /// Those lines, as printed (#1103).
    #[serde(default)]
    pub unreadable: Vec<String>,
    /// The discounts off the whole ticket (`REMISE CARTE`), in cents,
    /// negative or 0 (#1103).
    #[serde(default)]
    pub ticket_discount_cents: i64,
    pub lines: Vec<ReceiptLine>,
}

/// One line of `POST /groups/:id/receipts/:receipt_id/import` (#1041), as
/// the member corrected it. Mirrors apps/api's `ImportLine`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ReceiptImportLine {
    pub name: String,
    /// The stock line's category, set on a line the import creates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    pub quantity: f64,
    /// Blank: the default unit.
    #[serde(default)]
    pub unit: String,
    /// `None`: the reception's proposal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<ReceptionMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_on: Option<NaiveDate>,
    /// Read only with `to_budget`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price_cents: Option<i64>,
    /// Read only with `to_budget`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_category_id: Option<Uuid>,
    /// Left out of the import: neither validated nor written.
    #[serde(default)]
    pub excluded: bool,
    /// The article's type (#1136), a category id or `non-food`: written as
    /// the family's link for `name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_type: Option<String>,
}

/// `POST /groups/:id/receipts/:receipt_id/import` request body. Mirrors
/// apps/api's `ImportRequest`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ReceiptImportRequest {
    pub lines: Vec<ReceiptImportLine>,
    #[serde(default)]
    pub to_budget: bool,
    /// Read only with `to_budget`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paid_by: Option<Uuid>,
    /// The ticket's discount, negative, taken off the expenses (#1103).
    /// Read only with `to_budget`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticket_discount_cents: Option<i64>,
}

/// One line as the import wrote it. Mirrors `ImportedLineResponse`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ImportedReceiptLine {
    pub index: usize,
    pub mode: ReceptionMode,
    pub stock_item: StockItemResponse,
    #[serde(default)]
    pub budget_entry: Option<crate::dto::budget::BudgetEntryResponse>,
}

/// `POST /groups/:id/receipts/:receipt_id/import` response. Mirrors
/// `ReceiptImportResponse`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ReceiptImportResponse {
    pub receipt_id: Uuid,
    pub kept: bool,
    pub lines: Vec<ImportedReceiptLine>,
}
