//! Response shapes of the till receipt import (`apps/api/src/receipts/routes.rs`,
//! #1040), for `apps/web`'s SSR client. Kept field-for-field identical to
//! `apps/api`'s wire structs, as `dto::stocks` mirrors the stocks.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::dto::stocks::StockItemResponse;
use crate::validation::stocks::ReceptionMode;

/// How the category of an article was found. `alias`: once the ticket's
/// abbreviations are spelled out (`ECR` is « écrémé »), not an alias of
/// the taxonomy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ReceiptConfidence {
    Exact,
    Alias,
    Approximate,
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
    /// The total less the sum of the lines, in cents, when they differ.
    #[serde(default)]
    pub total_mismatch: Option<i64>,
    /// Lines of articles the reading could not read whole.
    pub unreadable_lines: usize,
    pub lines: Vec<ReceiptLine>,
}
