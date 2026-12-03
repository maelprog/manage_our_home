//! Request/response shapes for the Budget endpoints
//! (`apps/api/src/budget/entries.rs`), consumed by `apps/web`'s SSR client.
//! Kept field-for-field identical to `apps/api`'s wire structs so there is one
//! documented shape; only the fields `apps/web` needs are declared (serde
//! ignores extras on deserialize). The backend is *not* modified by this epic
//! — these mirror it, they don't replace it.
//!
//! `amount` is **euros** (`f64`) on the wire, matching the API boundary; the
//! backend converts to/from `amount_cents` internally. The front never does
//! money maths — it displays and parses the euro `f64` and leaves cents to the
//! backend (`validation::budget` for the display/parse helpers).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `POST /groups/:id/budget-entries` request body. Mirrors
/// `CreateBudgetEntryRequest`. `spent_at` is omitted from the wire when `None`
/// (the backend defaults it to today, the Paris day). `grocery_item_ids`
/// links the entry to grocery items of the family (#633), as the
/// `/budget/new` form's « Articles de courses » does (#533); an item already
/// linked to another entry is a 409 `grocery_item_already_priced`.
/// `grocery_item_id` is the API's older shorthand for one item, which no
/// form sends. `category_id` files the entry under a category (#532), none
/// under « Sans catégorie ». `paid_by` names the member of the family who
/// paid (#638), none « Personne »; a non-member is a 400
/// `paid_by_not_a_member`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct CreateBudgetEntryRequest {
    pub name: String,
    pub amount: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spent_at: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grocery_item_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grocery_item_ids: Vec<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paid_by: Option<Uuid>,
}

/// `PATCH /groups/:id/budget-entries/:entry_id` request body. Mirrors
/// `UpdateBudgetEntryRequest`. **No double-`Option`**: `spent_at` is `NOT NULL`
/// in the DB, so a plain `Option` means "leave as-is" only — there is no
/// "clear" state (unlike the grocery/stock quantity fields). Each field, when
/// present, overwrites; when omitted, the backend keeps the stored value.
///
/// `category_id` is the one double `Option` (#532): `Some(None)` goes out
/// as `null` and moves the entry to « Sans catégorie », `None` keeps its
/// category. `grocery_item_ids`, when present, replaces the items the entry
/// links to (#633) — `[]` unlinks them all —, and when left out keeps them.
/// `paid_by` is a double `Option` as `category_id` (#638): `Some(None)`
/// leaves the entry without a payer, `None` keeps its payer.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct UpdateBudgetEntryRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spent_at: Option<NaiveDate>,
    #[serde(
        default,
        deserialize_with = "deserialize_some",
        skip_serializing_if = "Option::is_none"
    )]
    pub category_id: Option<Option<Uuid>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grocery_item_ids: Option<Vec<Uuid>>,
    #[serde(
        default,
        deserialize_with = "deserialize_some",
        skip_serializing_if = "Option::is_none"
    )]
    pub paid_by: Option<Option<Uuid>>,
}

/// `POST /groups/:id/grocery-items/:item_id/price` request body. Mirrors
/// `SetGroceryItemPriceRequest`. Associates a price with a grocery item once
/// it's checked/bought; set again, it updates the entry the item is linked to
/// (`budget_entry_grocery_items`, #633), so a re-tap re-tarifies rather than
/// double-counting. An item linked to an entry that carries other items too
/// is a 409 `grocery_item_priced_with_others`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SetGroceryItemPriceRequest {
    pub amount: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spent_at: Option<NaiveDate>,
}

/// `GET/POST/PATCH /groups/:id/budget-entries[/:entry_id]` response body.
/// Mirrors `BudgetEntryResponse`. `grocery_items` lists the grocery items the
/// entry links to (#633) — the one priced on checkout, or those the entry was
/// given; `name` is denormalized so it survives the grocery item being
/// deleted. `amount` is euros.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct BudgetEntryResponse {
    pub id: Uuid,
    pub group_id: Uuid,
    pub created_by: Uuid,
    #[serde(default)]
    pub grocery_items: Vec<LinkedGroceryItem>,
    /// The entry's category (#532), `None` for « Sans catégorie ».
    #[serde(default)]
    pub category_id: Option<Uuid>,
    /// The member who paid (#638), `None` for nobody — or for a member who
    /// has since left the family.
    #[serde(default)]
    pub paid_by: Option<Uuid>,
    /// The till receipt the entry was imported from (#1045), `None` for an
    /// entry written by hand — and once its receipt is deleted.
    #[serde(default)]
    pub receipt_id: Option<Uuid>,
    pub name: String,
    pub amount: f64,
    pub spent_at: NaiveDate,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// `GET /groups/:id/budget-entries/:entry_id/receipt` response (#1045): the
/// till receipt an entry was imported from, kept as its proof. The API
/// answers with this very struct.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct EntryReceiptResponse {
    pub id: Uuid,
    /// The store read on the ticket, `None` when none was.
    #[serde(default)]
    pub store_name: Option<String>,
    /// The day read on the ticket, `None` when none was.
    #[serde(default)]
    pub purchased_on: Option<NaiveDate>,
    /// The file's type, sniffed at upload.
    pub mime_type: String,
    /// The name the file is served under (`validation::budget::receipt_filename`).
    pub filename: String,
    /// The file's path under the API, `…/receipt/content`.
    pub content_url: String,
    /// Every expense the ticket gave that is still there, the entry asked
    /// for included.
    pub entries: Vec<ReceiptExpense>,
}

/// One expense of a till receipt, `amount` in euros.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ReceiptExpense {
    pub id: Uuid,
    pub name: String,
    pub amount: f64,
}

/// A grocery item a budget entry links to. Mirrors `LinkedGroceryItem`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct LinkedGroceryItem {
    pub id: Uuid,
    pub name: String,
}

/// `GET /groups/:id/budget-entries` response envelope (`{ "entries": [...] }`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct BudgetEntryList {
    pub entries: Vec<BudgetEntryResponse>,
}

/// One month's cumulated spend. Mirrors `BudgetPeriodTotal`: `period` is the
/// first day of the month, `total` is euros (the backend sums `amount_cents`
/// then divides). The wire field is `total` (euros), *not* `total_cents`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct BudgetPeriodTotal {
    pub period: NaiveDate,
    pub total: f64,
}

/// `GET /groups/:id/budget-entries/summary` response envelope
/// (`{ "periods": [...], "month": {...} }`, newest month first). `month` is
/// the month asked for (`?month=YYYY-MM`, else the current one) against the
/// caps (#532); `None` when a response lacks it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct BudgetSummary {
    pub periods: Vec<BudgetPeriodTotal>,
    #[serde(default)]
    pub month: Option<BudgetMonthSummary>,
}

// -- Categories and caps (#532) -----------------------------------------------
//
// Unlike the shapes above, these are not mirrors: `apps/api` serializes and
// deserializes these very structs, so the backend and `apps/web` (#533)
// cannot drift. Caps are euros on the wire, cents in the database, as
// `amount`. A cap of `null` is « no cap ».

/// Serde's blanket `Option<T>` impl reads an explicit `null` and a missing key
/// as the same `None`; this `deserialize_with` runs only when the key is
/// present, so `Some(None)` — « clear it » — is reachable (see the twin in
/// `dto/grocery_list.rs`).
fn deserialize_some<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// A spending category of the family. `color` is one of
/// `validation::budget::CATEGORY_COLORS`, a named key, never a hex value.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct BudgetCategory {
    pub id: Uuid,
    pub group_id: Uuid,
    pub name: String,
    pub color: String,
    pub monthly_cap: Option<f64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// `GET /groups/:id/budget-categories` (`{ "categories": [...] }`, by name).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct BudgetCategoryList {
    pub categories: Vec<BudgetCategory>,
}

/// `POST /groups/:id/budget-categories` request body.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct CreateBudgetCategoryRequest {
    pub name: String,
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monthly_cap: Option<f64>,
}

/// `PATCH /groups/:id/budget-categories/:category_id` request body. A field
/// left out keeps its value; `monthly_cap: null` removes the cap.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct UpdateBudgetCategoryRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(
        default,
        deserialize_with = "deserialize_some",
        skip_serializing_if = "Option::is_none"
    )]
    pub monthly_cap: Option<Option<f64>>,
}

/// `GET` and `PUT /groups/:id/budget-settings`, response and request body:
/// the monthly cap for the whole family. `PUT` replaces it, so a body
/// without `monthly_cap` removes it, as `null` does.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct BudgetSettings {
    #[serde(default)]
    pub monthly_cap: Option<f64>,
}

/// `GET` and `PATCH /groups/:id/budget-alert-settings` response (#536): the
/// family's two switches of the cap alerts, both on unless turned off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct BudgetAlertSettings {
    /// The alerts on the family's monthly cap: 80 % reached, cap reached.
    pub global_cap_alerts: bool,
    /// The alerts on a category's cap: cap exceeded.
    pub category_cap_alerts: bool,
}

/// `PATCH /groups/:id/budget-alert-settings` request body: a switch named
/// is set, a switch left out keeps its value.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct UpdateBudgetAlertSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global_cap_alerts: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_cap_alerts: Option<bool>,
}

/// One category's spend over the summary's month.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct BudgetCategoryUsage {
    pub id: Uuid,
    pub name: String,
    pub color: String,
    pub total: f64,
    pub monthly_cap: Option<f64>,
    /// `validation::budget::cap_usage`: the total as a share of the cap,
    /// rounded down; `null` without a cap.
    pub percent: Option<i64>,
    /// The total is strictly above the cap.
    pub over_cap: bool,
}

/// The `month` member of `GET /groups/:id/budget-entries/summary`: one month
/// (`?month=YYYY-MM`, else the current one in Paris) against the caps. Every
/// category is listed, spent in or not, by name; `uncategorized` is the
/// spend filed under none (« Sans catégorie »). `total` is the whole month,
/// `uncategorized` included.
///
/// `payers` (#638) is the month's spend per member who paid some of it, the
/// largest first, and `without_payer` the spend nobody is named as having
/// paid: together, `total` again.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct BudgetMonthSummary {
    /// First day of the month.
    pub period: NaiveDate,
    pub total: f64,
    pub monthly_cap: Option<f64>,
    pub percent: Option<i64>,
    pub over_cap: bool,
    pub categories: Vec<BudgetCategoryUsage>,
    pub uncategorized: f64,
    #[serde(default)]
    pub payers: Vec<BudgetPayerTotal>,
    #[serde(default)]
    pub without_payer: f64,
}

/// One member's spend over the summary's month (#638), under the name they
/// go by now.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct BudgetPayerTotal {
    pub user_id: Uuid,
    pub display_name: String,
    pub total: f64,
}
