//! Request/response shapes for the Stocks endpoints
//! (`apps/api/src/stocks/items.rs`, and `stocks/reception.rs` since #472),
//! consumed by `apps/web`'s SSR client.
//! Kept field-for-field identical to `apps/api`'s wire structs so there is one
//! documented shape; only the fields `apps/web` needs are declared (serde
//! ignores extras on deserialize). The backend is *not* modified by this epic
//! — these mirror it, they don't replace it.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::validation::stocks::{ExpiryStatus, PackRounding, ReceptionMode};

/// `POST /groups/:id/stock-items` request body. Mirrors
/// `CreateStockItemRequest`. `category`/`reorder_threshold` are omitted from
/// the wire when `None` (the backend treats an absent `category` as `NULL`,
/// and an absent `quantity` as `0.0` — we always send `quantity`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct CreateStockItemRequest {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    pub quantity: f64,
    pub unit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reorder_threshold: Option<f64>,
    /// Nearest expiry date (#401). Omitted when `None` (no date).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_on: Option<NaiveDate>,
    /// EAN/UPC code (#402), as the scan returned it. Omitted when `None`.
    /// One article per code in a family: a second one is a 409.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub barcode: Option<String>,
}

/// Serde's blanket `Option<T>` impl collapses an explicit `null` and a missing
/// key to the same `None`, so a naive `Option<Option<T>>` can never observe
/// `Some(None)`. This `deserialize_with` only runs when the key is present and
/// deserializes the inner `Option<T>` (which *does* map `null` to `None`),
/// making `Some(None)` reachable again — matching the backend's identical
/// helper so this DTO is a faithful, round-trippable mirror. See
/// <https://github.com/serde-rs/serde/issues/984>.
fn deserialize_some<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// `PATCH /groups/:id/stock-items/:item_id` request body. Mirrors
/// `UpdateStockItemRequest`. For `category`/`reorder_threshold`/`expires_on` the outer
/// `Option` distinguishes "leave untouched" (`None`, omitted from the wire)
/// from "clear" (`Some(None)`, sent as `null`) from "set" (`Some(Some(v))`).
/// The quantity-adjust action sends only `quantity`; the full edit sends every
/// field.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct UpdateStockItemRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(
        default,
        deserialize_with = "deserialize_some",
        skip_serializing_if = "Option::is_none"
    )]
    pub category: Option<Option<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quantity: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(
        default,
        deserialize_with = "deserialize_some",
        skip_serializing_if = "Option::is_none"
    )]
    pub reorder_threshold: Option<Option<f64>>,
    #[serde(
        default,
        deserialize_with = "deserialize_some",
        skip_serializing_if = "Option::is_none"
    )]
    pub expires_on: Option<Option<NaiveDate>>,
}

/// `GET/POST/PATCH /groups/:id/stock-items[/:item_id]` response body. Mirrors
/// `StockItemResponse`. `low_stock` is derived by the backend on read
/// (`quantity <= reorder_threshold`), never stored.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct StockItemResponse {
    pub id: Uuid,
    pub group_id: Uuid,
    pub created_by: Uuid,
    pub name: String,
    pub category: Option<String>,
    pub quantity: f64,
    pub unit: String,
    pub reorder_threshold: Option<f64>,
    pub low_stock: bool,
    /// Nearest expiry date (#401).
    #[serde(default)]
    pub expires_on: Option<NaiveDate>,
    /// Derived by the backend on read from `expires_on` and today in
    /// Europe/Paris (`validation::stocks::expiry_status`), never stored.
    pub expiry_status: ExpiryStatus,
    /// EAN/UPC code (#402), `None` for an article entered without one.
    #[serde(default)]
    pub barcode: Option<String>,
    /// What the planned recipes would take from this line (#711), on
    /// `GET /groups/:id/stock-items` and its detail only: absent from the
    /// other responses, empty when no planned recipe uses it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planned_usage: Option<Vec<PlannedUsage>>,
}

/// One planned recipe's use of a stock line (#711): the quantity marking it
/// done would propose to take from that line (`preview_done`), in the line's
/// unit, scaled to the selection's number of people. 0 when that preview
/// proposes 0 from it (another unit, no quantity, an empty line).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct PlannedUsage {
    pub recipe_id: Uuid,
    pub recipe_name: String,
    pub quantity: f64,
    pub unit: String,
    /// Every ingredient of the recipe taking from this line is optional.
    pub is_optional: bool,
}

/// `GET /groups/:id/stock-items?sort=…` values. Absent → name order; the
/// backend 400s anything else (`invalid_sort`).
pub const SORT_BY_EXPIRY: &str = "expires_on";

/// `GET /groups/:id/stock-items` response envelope (`{ "items": [...] }`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct StockItemList {
    pub items: Vec<StockItemResponse>,
}

/// `POST /groups/:id/stock-items/scan` request body (#402): the string a
/// barcode decoder produced, or the code typed by hand, as is. Every check
/// on it happens in apps/api (`stocks::barcode`, `stocks::gs1`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ScanRequest {
    pub raw: String,
}

/// What Open Food Facts knows of a scanned product, kept only when the
/// record has a name (a nameless record reads as unknown).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ScannedProduct {
    pub name: String,
    /// The pack size as Open Food Facts writes it (`"400 g"`), free text.
    pub quantity: Option<String>,
    /// Open Food Facts' category tags (`"en:spreads"`).
    #[serde(default)]
    pub categories_tags: Vec<String>,
}

/// Where a pre-filled expiry date comes from: `gs1`, the date a GS1 2D code
/// carries (#403); `category`, the scan's day plus a default shelf life for
/// the product's Open Food Facts category (#404).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum ExpiresOnSource {
    Gs1,
    Category,
}

/// `POST /groups/:id/stock-items/scan` response body (#402). The scan
/// writes nothing to the family's stock: it reads the code, the stock and
/// the product record, and the page decides what to offer.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ScanResult {
    /// The code in its stored form (a UPC-A becomes its EAN-13, and the
    /// GTIN-14 of a GS1 2D code the EAN/UPC of the same product). A string
    /// that is not a code gets a 422 instead of a `ScanResult`, so this is
    /// always `Some` in a 200.
    pub code: Option<String>,
    /// A store's weighing label (GS1 prefixes 20–29, and 020–029 for a
    /// UPC-A in its EAN-13 form): Open Food Facts was
    /// not asked, and `product` is `None`.
    pub weighed: bool,
    /// `None` when the product is unknown, its record has no name, the code
    /// is a weighing label, an article of the family already carries the
    /// code, or Open Food Facts could not be reached.
    pub product: Option<ScannedProduct>,
    /// The family's article that already carries this code: a rescan adds
    /// to it rather than creating a second one.
    pub existing_item_id: Option<Uuid>,
    /// The product's pack size as Open Food Facts writes it (« 400 g », the
    /// text of `ScannedProduct::quantity`), when `existing_item_id` is
    /// `Some` and the product's record is in the cache — fresh or not:
    /// Open Food Facts is not asked for a code already in stock. The page
    /// adds that much to the article rather than one (#807).
    #[serde(default)]
    pub existing_pack_size: Option<String>,
    /// The date proposed for the article, in this order: the one a GS1 2D
    /// code carries (#403) — its expiry date `(17)`, else its best-before
    /// date `(15)`; else, when `product` is known, the scan's day (Paris)
    /// plus its category's default shelf life (#404); else `None`. Never
    /// written to an article by the scan: the page pre-fills it, or
    /// proposes it for the article already in stock.
    pub expires_on: Option<NaiveDate>,
    /// Where `expires_on` comes from; `Some` exactly when it is.
    pub expires_on_source: Option<ExpiresOnSource>,
    /// The French name of the category that gave `expires_on`, `Some`
    /// exactly when `expires_on_source` is `Category`.
    pub expires_on_category: Option<String>,
    /// The article's type the form proposes (#1135), when `product` is
    /// known: the family's link for the product's name (#903, `non-food`
    /// included), else the most specific of its Open Food Facts categories
    /// the taxonomy knows by a French name; else the type read from the
    /// product's name (#1138): its category, its suggestion, or `non-food`
    /// (« Non alimentaire »), marked by `guess`. `None` when `product` is
    /// unknown.
    #[serde(default)]
    pub item_type: Option<ScannedType>,
    /// The last Open Food Facts category of `product` — Open Food Facts
    /// lists from the broadest — as it writes it (`fr:pate-de-noisettes`),
    /// when none of its categories is one the taxonomy knows by a French
    /// name and no link gives a type: the form says it found no equivalent
    /// (#1135).
    #[serde(default)]
    pub unmatched_category: Option<String>,
}

/// A type proposed for a scanned article (#1135): a value
/// `PUT …/ingredient-links/{name}` takes, its French name, and whether it
/// is the family's link for the product's name rather than a category of
/// the product.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ScannedType {
    pub tag: String,
    pub label: String,
    #[serde(default)]
    pub from_link: bool,
    /// Set when the type is read from the article's name alone (#1138):
    /// how. Absent for the family's link, a scanned product's category, or
    /// the category a ticket's label names whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guess: Option<TypeGuess>,
}

/// How a type was read from an article's name alone (#1138), always to be
/// confirmed:
///
/// - `name`: the name is one of the taxonomy (`Lait demi-écrémé Lactel`);
/// - `suggestion`: its words hold, in any order, those of a name of two
///   words or more (`Car olives vertes`), wrong more often;
/// - `non_food`: nothing recognised — « Non alimentaire » by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum TypeGuess {
    Name,
    Suggestion,
    NonFood,
}

/// `POST /groups/:id/type-proposal` (#1138): an article's name as typed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct TypeProposalRequest {
    pub name: String,
}

/// Its answer: the type proposed for that name, none for a blank name or
/// one too long to link.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct TypeProposal {
    pub item_type: Option<ScannedType>,
}

/// One article of `POST /groups/:id/stock-items/reception` (#471). Mirrors
/// apps/api's `ReceivedItem`: every field but the grocery item's id is
/// optional, and an absent one takes the grocery item's value (an absent
/// `mode`, the default proposal). Omitted from the wire when `None`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ReceivedItemRequest {
    pub grocery_item_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quantity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_on: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<ReceptionMode>,
    /// The article's type (#1137), a category id or `non-food`: written as
    /// the family's link for its name when it makes a new stock line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_type: Option<String>,
}

/// `POST /groups/:id/stock-items/reception` request body (#471): the lot,
/// applied in its order and in one transaction.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ReceiveRequest {
    pub items: Vec<ReceivedItemRequest>,
}

/// One line of `GET`/`POST /groups/:id/stock-items/reception` (#471).
/// Mirrors apps/api's `ReceptionLineResponse`: the article as it enters the
/// stock, its mode, and the stock line concerned — on `GET` the existing
/// line a merge would add to (`None` for `new`, and for a merge into the
/// line an earlier article of the lot creates), on `POST` the line as the
/// reception left it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ReceptionLine {
    pub grocery_item_id: Uuid,
    pub name: String,
    pub quantity: f64,
    pub unit: String,
    #[serde(default)]
    pub expires_on: Option<NaiveDate>,
    pub mode: ReceptionMode,
    #[serde(default)]
    pub stock_item: Option<StockItemResponse>,
    /// On `GET`, the packs of a scanned article the pre-filled quantity
    /// comes to (#824), for the form's hint.
    #[serde(default)]
    pub pack: Option<PackRounding>,
    /// On `GET`, the type proposed for the article (#1137): the family's
    /// link for its name (`from_link`), else the type of the stock line it
    /// would merge into, by its scanned product's categories; else the type
    /// read from the name (#1138): its category, its suggestion, or
    /// `non-food` (« Non alimentaire »), marked by `guess`.
    #[serde(default)]
    pub item_type: Option<ScannedType>,
}

/// `GET`/`POST /groups/:id/stock-items/reception` response envelope
/// (`{ "items": [...] }`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ReceptionList {
    pub items: Vec<ReceptionLine>,
}

/// `GET /groups/:id/stocks/expiring_count` (#564): the active family's
/// articles in stock (quantity above 0) whose date is past or within
/// `EXPIRY_SOON_DAYS` — the number on the Stocks tab's pastille.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ExpiringStockCount {
    pub expiring_count: i64,
}
