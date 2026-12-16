//! Receiving the groceries into the stock (#471). The checked items of the
//! shopping list are received as one lot: each one is added to an existing
//! stock line (`merge`) or makes a line of its own (`new`), and leaves the
//! list — all in one transaction, so a lot with a single bad item applies
//! nothing.
//!
//! The default mode is per article (`merge_target` in the shared crate): an
//! article merges into a line of the same name and unit unless a date
//! different from that line's is typed. `GET` returns that proposal for the
//! checked items so the web can pre-fill its form; `POST` applies a lot,
//! falling back to the same rule for an item sent without a mode. Both plan
//! the lot with the same function (`plan`), so a lot sent back as `GET`
//! proposed it is applied exactly as proposed.
//!
//! An article named as a scanned stock line enters the stock in that line's
//! unit when its own converts into it (#824, `scanned_entry`): 800 g of
//! « Sucre en poudre » scanned in kilograms enter as 0,8 kg, and so merge
//! into it. `GET` still pre-fills the quantity and the unit of the list,
//! with the packs they come to (`grocery_list::packs`) for the form's hint.
//!
//! An article may carry its type (#1137, `item_type`): `GET` proposes one
//! (`proposed_type`), `POST` writes it as the family's link for the
//! article's name (`stocks::ingredient_links`), as the article forms do
//! (#1135), within the same transaction — only for an article that makes a
//! new line: one added to an existing line leaves it its type (user
//! arbitration of 2026-12-16). Every type sent is checked, whatever the
//! article's mode.
//!
//! Permissions (user arbitration of 2026-10-25): those of stock creation,
//! any group member — `can_modify` is deliberately not called. A member
//! receives, and so removes from the list, items another member added; a
//! merge is a quantity-only adjustment, which any member may already make.

use axum::extract::{Path, State};
use axum::response::IntoResponse;
use axum::Json;
use chrono::NaiveDate;
use manage_our_home_shared::dto::stocks::ScannedType;
use manage_our_home_shared::validation::stocks::{
    merge_target, normalize_unit, scanned_entry, PackRounding, ReceptionMode, StockCandidate,
    MAX_QUANTITY,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

use crate::auth::session::{scoped_tx, AuthUser};
use crate::error::{AppError, AppResult};
use crate::grocery_list::packs::{packs_for, scanned_packs};
use crate::groups::require_role;
use crate::recipes::taxonomy::{taxonomy, Taxonomy};
use crate::stocks::ingredient_links::{
    family_links, link_key, name_type, put_links, validate_link, LinkTag,
};
use crate::stocks::items::{today, StockItemResponse, StockItemRow};
use crate::stocks::scan::scanned_type;
use crate::AppState;

/// `POST /groups/:id/stock-items/reception` body.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct ReceiveRequest {
    pub items: Vec<ReceivedItem>,
}

/// One received article. Every field but the grocery item's id is optional:
/// an absent one takes the grocery item's value (see `received_line`).
#[derive(Deserialize, utoipa::ToSchema)]
pub struct ReceivedItem {
    pub grocery_item_id: Uuid,
    pub name: Option<String>,
    pub quantity: Option<f64>,
    pub unit: Option<String>,
    pub expires_on: Option<NaiveDate>,
    /// Absent → the default proposal (`merge_target`).
    pub mode: Option<ReceptionMode>,
    /// The article's type (#1137): a value `PUT …/ingredient-links/{name}`
    /// takes — a category id the taxonomy has, or `non-food` — written as
    /// the family's link for the article's name when it makes a new line.
    /// Blank or left out: no link written, none removed.
    #[serde(default)]
    pub item_type: Option<String>,
}

/// One line of the reception: the article as it enters the stock, its mode,
/// and the stock line concerned — on `GET` the existing line a merge would
/// add to (`null` for `new`, and for a merge into the line an earlier
/// article of the lot creates), on `POST` the line as the reception left it.
#[derive(Serialize, utoipa::ToSchema)]
pub struct ReceptionLineResponse {
    pub grocery_item_id: Uuid,
    pub name: String,
    pub quantity: f64,
    pub unit: String,
    pub expires_on: Option<NaiveDate>,
    pub mode: ReceptionMode,
    pub stock_item: Option<StockItemResponse>,
    /// On `GET`, the packs of a scanned article the pre-filled quantity
    /// comes to (#824, `grocery_list::packs`), for the form's hint; absent
    /// otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pack: Option<PackRounding>,
    /// On `GET`, the type proposed for the article (#1137,
    /// `proposed_type`): the family's link for its name (`from_link`), else
    /// the type of the stock line it would merge into, else the type read
    /// from its name (`guess`, #1138). Absent when the article is not
    /// proposed (on `POST`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item_type: Option<ScannedType>,
}

/// The grocery-item fields a received article falls back on.
struct GroceryLine {
    id: Uuid,
    name: String,
    quantity: Option<f64>,
    unit: Option<String>,
}

/// An article as it enters the stock, once its defaults are applied.
#[derive(Debug, PartialEq)]
pub(crate) struct Line {
    pub(crate) name: String,
    pub(crate) quantity: f64,
    pub(crate) unit: String,
    pub(crate) expires_on: Option<NaiveDate>,
}

/// The lot must name at least one item, and each item once.
fn check_lot(ids: &[Uuid]) -> AppResult<()> {
    if ids.is_empty() {
        return Err(AppError::BadRequest("items_required".into()));
    }
    let mut seen = HashSet::with_capacity(ids.len());
    if !ids.iter().all(|id| seen.insert(id)) {
        return Err(AppError::BadRequest("duplicate_grocery_item".into()));
    }
    Ok(())
}

/// Applies the grocery item's values to the fields the article leaves out:
/// its name, its quantity (1 when the list had none), its unit (normalized
/// like a stock creation, #458). The name must not be blank and the
/// quantity must be positive and at most `MAX_QUANTITY`.
fn received_line(item: &ReceivedItem, grocery: &GroceryLine) -> AppResult<Line> {
    let name = item.name.as_deref().unwrap_or(&grocery.name).trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("name_required".into()));
    }
    let quantity = item.quantity.or(grocery.quantity).unwrap_or(1.0);
    if !quantity.is_finite() || quantity > MAX_QUANTITY {
        return Err(AppError::BadRequest("quantity_too_large".into()));
    }
    if quantity <= 0.0 {
        return Err(AppError::BadRequest("quantity_must_be_positive".into()));
    }
    let unit = item
        .unit
        .as_deref()
        .or(grocery.unit.as_deref())
        .unwrap_or("");
    Ok(Line {
        name: name.to_string(),
        quantity,
        unit: normalize_unit(unit),
        expires_on: item.expires_on,
    })
}

/// The stock line the article goes to: `Some(id)` to merge, `None` for a
/// new line. Without a mode, the default proposal; `merge` with nothing to
/// merge into is a conflict.
fn resolve_target(mode: Option<ReceptionMode>, proposal: Option<Uuid>) -> AppResult<Option<Uuid>> {
    match mode {
        None => Ok(proposal),
        Some(ReceptionMode::New) => Ok(None),
        Some(ReceptionMode::Merge) => proposal
            .map(Some)
            .ok_or_else(|| AppError::Conflict("no_stock_to_merge".into())),
    }
}

/// Where an article of a lot goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// A line of its own.
    New,
    /// An existing stock line.
    Stock(Uuid),
    /// The line an earlier article of the same lot creates (its index in
    /// the lot).
    Lot(usize),
}

impl Target {
    pub(crate) fn mode(self) -> ReceptionMode {
        match self {
            Target::New => ReceptionMode::New,
            Target::Stock(_) | Target::Lot(_) => ReceptionMode::Merge,
        }
    }
}

/// Plans a lot, article by article in its order, so that `GET` proposes
/// exactly what `POST` applies. An article that makes a new line is, for the
/// articles after it, a candidate like any stock line, under its grocery
/// item's id: two « lait » of one lot give `new` then `merge`.
pub(crate) fn plan<'a>(
    articles: &[(Uuid, &'a Line, Option<ReceptionMode>)],
    stock: &[StockCandidate<'a>],
) -> AppResult<Vec<Target>> {
    let mut candidates = stock.to_vec();
    // The grocery item id each new line of the lot is a candidate under,
    // and the index of the article that creates it.
    let mut created: Vec<(Uuid, usize)> = Vec::new();
    let mut targets = Vec::with_capacity(articles.len());
    for (index, (grocery_item_id, line, mode)) in articles.iter().enumerate() {
        let proposal = merge_target(&line.name, &line.unit, line.expires_on, &candidates);
        let target = match resolve_target(*mode, proposal)? {
            Some(id) => match created.iter().find(|(c, _)| *c == id) {
                Some(&(_, creator)) => Target::Lot(creator),
                None => Target::Stock(id),
            },
            None => {
                candidates.push(StockCandidate {
                    id: *grocery_item_id,
                    name: &line.name,
                    unit: &line.unit,
                    expires_on: line.expires_on,
                });
                created.push((*grocery_item_id, index));
                Target::New
            }
        };
        targets.push(target);
    }
    Ok(targets)
}

/// The article in the unit of the scanned stock line of its name, when its
/// own converts into it (`scanned_entry`, #824); as it is otherwise.
pub(crate) fn in_scanned_unit(line: &Line, stock: &[StockItemRow]) -> Line {
    let scanned: Vec<StockCandidate<'_>> = stock
        .iter()
        .filter(|s| s.barcode.is_some())
        .map(|s| StockCandidate {
            id: s.id,
            name: &s.name,
            unit: &s.unit,
            expires_on: s.expires_on,
        })
        .collect();
    let (quantity, unit) = scanned_entry(&line.name, line.quantity, &line.unit, &scanned)
        .unwrap_or((line.quantity, line.unit.clone()));
    Line {
        name: line.name.clone(),
        quantity,
        unit,
        expires_on: line.expires_on,
    }
}

pub(crate) fn candidates(stock: &[StockItemRow]) -> Vec<StockCandidate<'_>> {
    stock
        .iter()
        .map(|s| StockCandidate {
            id: s.id,
            name: &s.name,
            unit: &s.unit,
            expires_on: s.expires_on,
        })
        .collect()
}

/// The type `GET` proposes for an article (#1137, user arbitration of
/// 2026-12-16): the family's link for its name (`links`, key → link,
/// `family_links`), `non-food` included; else, when the article would merge
/// into a stock line, that line's type — the most specific of its scanned
/// product's Open Food Facts categories (`merge_into`) the taxonomy names in
/// French, as a scan proposes it (`scanned_type`); else the type read from
/// its name, to be confirmed (#1138, `name_type`): « Non alimentaire » when
/// nothing is recognised. The line's own link is the article's: a merge
/// goes into a line of the same name.
pub(crate) fn proposed_type(
    taxonomy: &Taxonomy,
    links: &HashMap<String, String>,
    name: &str,
    merge_into: Option<&[String]>,
) -> Option<ScannedType> {
    let linked = links.get(&link_key(name)).map(String::as_str);
    if let Some(tag) = linked.and_then(|id| LinkTag::parse(taxonomy, id)) {
        return Some(ScannedType {
            tag: tag.id(taxonomy).to_string(),
            label: tag.label(taxonomy).to_string(),
            from_link: true,
            guess: None,
        });
    }
    let merged = merge_into.and_then(|categories| scanned_type(taxonomy, None, categories).0);
    Some(merged.unwrap_or_else(|| name_type(taxonomy, name)))
}

/// The type sent for an article (#1137), checked as
/// `PUT …/ingredient-links/{name}` checks a link for its name: blank or
/// left out, none; else 400 `unknown_tag`, `name_too_long` or
/// `name_required`.
pub(crate) fn item_link(
    name: &str,
    item_type: Option<&str>,
) -> AppResult<Option<(String, LinkTag)>> {
    match item_type.map(str::trim) {
        Some(tag) if !tag.is_empty() => {
            let (_, key, tag) = validate_link(taxonomy(), name, tag)
                .map_err(|code| AppError::BadRequest(code.into()))?;
            Ok(Some((key, tag)))
        }
        _ => Ok(None),
    }
}

/// An article of a lot, the link its type gives its name (the name's key,
/// and what it points to), and where it goes.
pub(crate) type TypedArticle<'a, 'b> = (&'a Line, Option<&'b (String, LinkTag)>, Target);

/// The links a reception writes (#1137): the type of an article that makes
/// a new line, as its name's link — one per name, the last article's, in
/// the order the names first come. An article added to a line, of the stock
/// or of the lot, writes none: that line keeps its type.
pub(crate) fn links_to_write<'a>(
    articles: &[TypedArticle<'a, '_>],
) -> Vec<(String, &'a str, LinkTag)> {
    let mut links: Vec<(String, &str, LinkTag)> = Vec::new();
    for (line, link, target) in articles {
        let (Some((key, tag)), Target::New) = (link, target) else {
            continue;
        };
        let name = line.name.as_str();
        match links.iter_mut().find(|(k, ..)| k == key) {
            Some(held) => *held = (key.clone(), name, *tag),
            None => links.push((key.clone(), name, *tag)),
        }
    }
    links
}

/// Writes one article of a lot: added to the stock line `merge_into`, or a
/// line of its own, created by `created_by` with `category`. Shared by the
/// reception and the import of a till receipt (#1041). A merge that would
/// carry the line past `MAX_QUANTITY` is a 400 `quantity_too_large`, into a
/// line gone meanwhile a 404.
pub(crate) async fn write_line(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    group_id: Uuid,
    created_by: Uuid,
    line: &Line,
    category: Option<&str>,
    merge_into: Option<Uuid>,
) -> AppResult<StockItemRow> {
    Ok(match merge_into {
        // The increment is done by the database, so a concurrent quantity
        // adjustment is not lost; the guard keeps the sum under
        // `MAX_QUANTITY` (and `float8` from overflowing) without computing
        // it first.
        Some(stock_id) => match sqlx::query_as!(
            StockItemRow,
            r#"
            UPDATE stock_items SET quantity = quantity + $3, updated_at = now()
            WHERE id = $1 AND group_id = $2 AND quantity <= $4::float8 - $3::float8
            RETURNING id, group_id, created_by, name, category, quantity, unit, reorder_threshold, expires_on, barcode
            "#,
            stock_id,
            group_id,
            line.quantity,
            MAX_QUANTITY,
        )
        .fetch_optional(&mut **tx)
        .await?
        {
            Some(row) => row,
            None => {
                let exists = sqlx::query_scalar!(
                    r#"SELECT EXISTS (SELECT 1 FROM stock_items WHERE id = $1 AND group_id = $2) AS "exists!""#,
                    stock_id,
                    group_id,
                )
                .fetch_one(&mut **tx)
                .await?;
                return Err(if exists {
                    AppError::BadRequest("quantity_too_large".into())
                } else {
                    AppError::NotFound
                });
            }
        },
        None => sqlx::query_as!(
            StockItemRow,
            r#"
            INSERT INTO stock_items (group_id, created_by, name, category, quantity, unit, expires_on)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING id, group_id, created_by, name, category, quantity, unit, reorder_threshold, expires_on, barcode
            "#,
            group_id,
            created_by,
            line.name,
            category,
            line.quantity,
            line.unit,
            line.expires_on,
        )
        .fetch_one(&mut **tx)
        .await?,
    })
}

/// The default proposal for each checked item of the list, pre-filled with
/// the item's values and no date.
#[utoipa::path(
    get,
    path = "/groups/{id}/stock-items/reception",
    tag = "stocks",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
    ),
    responses(
        (status = 200, description = "The checked grocery items waiting to be put in stock", body = crate::api_docs::schemas::ReceptionList),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn get_reception(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
) -> AppResult<impl IntoResponse> {
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    require_role(&mut tx, group_id, auth.user_id).await?;

    let checked = sqlx::query_as!(
        GroceryLine,
        r#"SELECT id, name, quantity, unit FROM grocery_items
           WHERE group_id = $1 AND checked = true ORDER BY name, id"#,
        group_id,
    )
    .fetch_all(&mut *tx)
    .await?;
    let stock = sqlx::query_as!(
        StockItemRow,
        r#"SELECT id, group_id, created_by, name, category, quantity, unit, reorder_threshold, expires_on, barcode
           FROM stock_items WHERE group_id = $1"#,
        group_id,
    )
    .fetch_all(&mut *tx)
    .await?;
    let packs = scanned_packs(&mut tx, group_id).await?;
    let links = family_links(&mut tx, group_id).await?;
    // The scanned lines' Open Food Facts categories, for the type of the
    // line an article would merge into. `off_products` is the public Open
    // Food Facts cache (no RLS, see migration 0026).
    let scanned_categories: HashMap<Uuid, Vec<String>> = sqlx::query!(
        r#"SELECT s.id, o.categories_tags FROM stock_items s
           JOIN off_products o ON o.code = s.barcode
           WHERE s.group_id = $1"#,
        group_id,
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|r| (r.id, r.categories_tags))
    .collect();
    tx.commit().await?;

    // A checked item the list holds with a zero quantity (or one above
    // `MAX_QUANTITY`) cannot be pre-filled; the POST refuses it the same way.
    let received: Vec<(Uuid, Line)> = checked
        .iter()
        .filter_map(|grocery| {
            let item = ReceivedItem {
                grocery_item_id: grocery.id,
                name: None,
                quantity: None,
                unit: None,
                expires_on: None,
                mode: None,
                item_type: None,
            };
            received_line(&item, grocery).ok().map(|l| (grocery.id, l))
        })
        .collect();
    // The lot as the web would send it back unchanged, in this order, and
    // as `POST` enters it: in the unit of a scanned line of its name.
    let entered: Vec<Line> = received
        .iter()
        .map(|(_, l)| in_scanned_unit(l, &stock))
        .collect();
    let articles: Vec<_> = received
        .iter()
        .zip(&entered)
        .map(|((id, _), l)| (*id, l, None))
        .collect();
    let targets = plan(&articles, &candidates(&stock))?;

    let today = today();
    let lines: Vec<ReceptionLineResponse> = received
        .into_iter()
        .zip(targets)
        .map(|((grocery_item_id, line), target)| ReceptionLineResponse {
            item_type: proposed_type(
                taxonomy(),
                &links,
                &line.name,
                match target {
                    Target::Stock(id) => Some(
                        scanned_categories
                            .get(&id)
                            .map(Vec::as_slice)
                            .unwrap_or_default(),
                    ),
                    Target::New | Target::Lot(_) => None,
                },
            ),
            pack: packs_for(
                taxonomy(),
                &line.name,
                Some(line.quantity),
                Some(&line.unit),
                &packs,
            ),
            grocery_item_id,
            name: line.name,
            quantity: line.quantity,
            unit: line.unit,
            expires_on: None,
            mode: target.mode(),
            stock_item: match target {
                Target::Stock(id) => stock
                    .iter()
                    .find(|s| s.id == id)
                    .map(|s| StockItemResponse::from_row(s.clone(), today)),
                Target::New | Target::Lot(_) => None,
            },
        })
        .collect();

    Ok(Json(json!({ "items": lines })))
}

/// Receives a lot of grocery items into the stock, in one transaction: an
/// item of another group (or already gone) is a 404 and an invalid one a
/// 400/409, and either leaves the list and the stock untouched. Open to any
/// group member, whoever added the items (see the module doc).
#[utoipa::path(
    post,
    path = "/groups/{id}/stock-items/reception",
    tag = "stocks",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
    ),
    request_body = ReceiveRequest,
    responses(
        (status = 200, description = "Items put in stock; what is left to receive", body = crate::api_docs::schemas::ReceptionList),
        (status = 400, description = "`items_required`, `duplicate_grocery_item`, `name_required`, `quantity_must_be_positive`, `quantity_too_large`, or, for an article's type, `unknown_tag`, `name_too_long` or `name_required`", body = manage_our_home_shared::dto::auth::ErrorResponse),
        (status = 404, description = "`not_found`: no such grocery item", body = manage_our_home_shared::dto::auth::ErrorResponse),
        (status = 409, description = "`no_stock_to_merge`, or `link_limit_reached`", body = manage_our_home_shared::dto::auth::ErrorResponse),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn receive(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
    Json(body): Json<ReceiveRequest>,
) -> AppResult<impl IntoResponse> {
    let ids: Vec<Uuid> = body.items.iter().map(|i| i.grocery_item_id).collect();
    check_lot(&ids)?;

    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    require_role(&mut tx, group_id, auth.user_id).await?;

    // FOR UPDATE: a concurrent reception of the same items waits for this
    // one, then finds them gone (404) instead of receiving them twice.
    let groceries = sqlx::query_as!(
        GroceryLine,
        r#"SELECT id, name, quantity, unit FROM grocery_items
           WHERE group_id = $1 AND id = ANY($2) FOR UPDATE"#,
        group_id,
        &ids,
    )
    .fetch_all(&mut *tx)
    .await?;
    if groceries.len() != ids.len() {
        return Err(AppError::NotFound);
    }

    let stock = sqlx::query_as!(
        StockItemRow,
        r#"SELECT id, group_id, created_by, name, category, quantity, unit, reorder_threshold, expires_on, barcode
           FROM stock_items WHERE group_id = $1"#,
        group_id,
    )
    .fetch_all(&mut *tx)
    .await?;

    let mut lines = Vec::with_capacity(body.items.len());
    let mut types = Vec::with_capacity(body.items.len());
    for item in &body.items {
        let grocery = groceries
            .iter()
            .find(|g| g.id == item.grocery_item_id)
            .ok_or(AppError::NotFound)?;
        let line = in_scanned_unit(&received_line(item, grocery)?, &stock);
        // Last, as `PUT …/ingredient-links/{name}` checks it.
        types.push(item_link(&line.name, item.item_type.as_deref())?);
        lines.push(line);
    }
    let articles: Vec<_> = body
        .items
        .iter()
        .zip(&lines)
        .map(|(item, line)| (item.grocery_item_id, line, item.mode))
        .collect();
    let targets = plan(&articles, &candidates(&stock))?;
    // The types (#1137): the link of each name that makes a new line.
    let typed: Vec<_> = lines
        .iter()
        .zip(&types)
        .zip(&targets)
        .map(|((line, link), target)| (line, link.as_ref(), *target))
        .collect();
    put_links(&mut tx, group_id, auth.user_id, &links_to_write(&typed)).await?;

    // The id of the line each article of the lot ended on, for the
    // articles that merge into a line an earlier one created.
    let mut landed: Vec<Uuid> = Vec::with_capacity(lines.len());
    let mut received = Vec::with_capacity(lines.len());
    for ((item, line), target) in body.items.iter().zip(lines).zip(targets) {
        let merge_into = match target {
            Target::Stock(id) => Some(id),
            Target::Lot(creator) => Some(landed[creator]),
            Target::New => None,
        };
        let row = write_line(&mut tx, group_id, auth.user_id, &line, None, merge_into).await?;
        landed.push(row.id);
        received.push((item.grocery_item_id, line, target.mode(), row));
    }

    sqlx::query!(
        "DELETE FROM grocery_items WHERE group_id = $1 AND id = ANY($2)",
        group_id,
        &ids,
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    let today = today();
    let lines: Vec<ReceptionLineResponse> = received
        .into_iter()
        .map(|(grocery_item_id, line, mode, row)| ReceptionLineResponse {
            grocery_item_id,
            name: line.name,
            quantity: line.quantity,
            unit: line.unit,
            expires_on: line.expires_on,
            mode,
            stock_item: Some(StockItemResponse::from_row(row, today)),
            pack: None,
            item_type: None,
        })
        .collect();

    Ok(Json(json!({ "items": lines })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grocery(quantity: Option<f64>, unit: Option<&str>) -> GroceryLine {
        GroceryLine {
            id: Uuid::nil(),
            name: "Lait".into(),
            quantity,
            unit: unit.map(str::to_string),
        }
    }

    fn bare() -> ReceivedItem {
        ReceivedItem {
            grocery_item_id: Uuid::nil(),
            name: None,
            quantity: None,
            unit: None,
            expires_on: None,
            mode: None,
            item_type: None,
        }
    }

    fn bad_request(r: AppResult<impl std::fmt::Debug>) -> String {
        match r {
            Err(AppError::BadRequest(code)) => code,
            other => panic!("expected a 400, got {other:?}"),
        }
    }

    #[test]
    fn an_empty_lot_is_refused() {
        assert_eq!(bad_request(check_lot(&[])), "items_required");
    }

    #[test]
    fn an_item_named_twice_in_the_lot_is_refused() {
        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);
        assert_eq!(bad_request(check_lot(&[a, b, a])), "duplicate_grocery_item");
    }

    #[test]
    fn distinct_items_make_a_valid_lot() {
        assert!(check_lot(&[Uuid::from_u128(1), Uuid::from_u128(2)]).is_ok());
    }

    #[test]
    fn a_bare_item_takes_the_grocery_items_values() {
        let line = received_line(&bare(), &grocery(Some(2.0), Some("L"))).unwrap();
        assert_eq!(
            line,
            Line {
                name: "Lait".into(),
                quantity: 2.0,
                unit: "L".into(),
                expires_on: None,
            }
        );
    }

    #[test]
    fn the_received_values_override_the_grocery_items() {
        let date = NaiveDate::from_ymd_opt(2026, 11, 5).unwrap();
        let item = ReceivedItem {
            name: Some("  Lait demi-écrémé ".into()),
            quantity: Some(6.0),
            unit: Some(" bouteille ".into()),
            expires_on: Some(date),
            ..bare()
        };
        let line = received_line(&item, &grocery(Some(2.0), Some("L"))).unwrap();
        assert_eq!(
            line,
            Line {
                name: "Lait demi-écrémé".into(),
                quantity: 6.0,
                unit: "bouteille".into(),
                expires_on: Some(date),
            }
        );
    }

    #[test]
    fn without_any_quantity_one_unit_is_received() {
        let line = received_line(&bare(), &grocery(None, None)).unwrap();
        assert_eq!(line.quantity, 1.0);
        assert_eq!(line.unit, "unité");
    }

    #[test]
    fn a_blank_unit_becomes_the_default_one() {
        let item = ReceivedItem {
            unit: Some("  ".into()),
            ..bare()
        };
        let line = received_line(&item, &grocery(Some(2.0), Some("L"))).unwrap();
        assert_eq!(line.unit, "unité");
    }

    #[test]
    fn a_blank_name_is_refused() {
        let item = ReceivedItem {
            name: Some("   ".into()),
            ..bare()
        };
        assert_eq!(
            bad_request(received_line(&item, &grocery(None, None))),
            "name_required"
        );
    }

    #[test]
    fn a_zero_or_negative_quantity_is_refused() {
        for q in [0.0, -1.0] {
            let item = ReceivedItem {
                quantity: Some(q),
                ..bare()
            };
            assert_eq!(
                bad_request(received_line(&item, &grocery(None, None))),
                "quantity_must_be_positive",
                "{q}"
            );
        }
        // A list item saved with a zero quantity cannot be received as is.
        assert_eq!(
            bad_request(received_line(&bare(), &grocery(Some(0.0), None))),
            "quantity_must_be_positive"
        );
    }

    #[test]
    fn a_quantity_above_the_bound_is_refused() {
        let item = ReceivedItem {
            quantity: Some(MAX_QUANTITY * 2.0),
            ..bare()
        };
        assert_eq!(
            bad_request(received_line(&item, &grocery(None, None))),
            "quantity_too_large"
        );
        // A list item saved with a huge quantity cannot be received as is.
        assert_eq!(
            bad_request(received_line(&bare(), &grocery(Some(1e308), None))),
            "quantity_too_large"
        );
        let at_bound = ReceivedItem {
            quantity: Some(MAX_QUANTITY),
            ..bare()
        };
        assert!(received_line(&at_bound, &grocery(None, None)).is_ok());
    }

    #[test]
    fn a_non_finite_quantity_is_refused() {
        for q in [f64::INFINITY, f64::NAN] {
            let item = ReceivedItem {
                quantity: Some(q),
                ..bare()
            };
            assert!(
                matches!(
                    received_line(&item, &grocery(None, None)),
                    Err(AppError::BadRequest(_))
                ),
                "{q}"
            );
        }
    }

    fn article(name: &str, unit: &str, expires_on: Option<NaiveDate>) -> Line {
        Line {
            name: name.into(),
            quantity: 1.0,
            unit: unit.into(),
            expires_on,
        }
    }

    fn gid(n: u128) -> Uuid {
        Uuid::from_u128(1000 + n)
    }

    #[test]
    fn two_articles_of_one_lot_without_stock_give_new_then_merge() {
        let a = article("Lait", "L", None);
        let b = article("lait", "L", None);
        let lot = [(gid(1), &a, None), (gid(2), &b, None)];
        assert_eq!(plan(&lot, &[]).unwrap(), vec![Target::New, Target::Lot(0)]);
    }

    #[test]
    fn an_article_matching_the_stock_merges_into_it() {
        let milk = Uuid::from_u128(1);
        let stock = [StockCandidate {
            id: milk,
            name: "Lait",
            unit: "L",
            expires_on: None,
        }];
        let a = article("lait", "L", None);
        let b = article("lait", "L", None);
        let lot = [(gid(1), &a, None), (gid(2), &b, None)];
        assert_eq!(
            plan(&lot, &stock).unwrap(),
            vec![Target::Stock(milk), Target::Stock(milk)]
        );
    }

    #[test]
    fn a_forced_new_line_is_a_candidate_for_the_articles_after_it() {
        let date = NaiveDate::from_ymd_opt(2026, 11, 5);
        let a = article("Lait", "L", date);
        let b = article("Lait", "L", date);
        let c = article("Lait", "L", None);
        let lot = [
            (gid(1), &a, Some(ReceptionMode::New)),
            (gid(2), &b, None),
            (gid(3), &c, Some(ReceptionMode::Merge)),
        ];
        assert_eq!(
            plan(&lot, &[]).unwrap(),
            vec![Target::New, Target::Lot(0), Target::Lot(0)]
        );
    }

    #[test]
    fn a_lot_line_dated_differently_is_not_merged_into() {
        let a = article("Lait", "L", NaiveDate::from_ymd_opt(2026, 11, 1));
        let b = article("Lait", "L", NaiveDate::from_ymd_opt(2026, 11, 5));
        let lot = [(gid(1), &a, None), (gid(2), &b, None)];
        assert_eq!(plan(&lot, &[]).unwrap(), vec![Target::New, Target::New]);
    }

    #[test]
    fn a_forced_merge_with_nothing_to_merge_into_refuses_the_plan() {
        let a = article("Lait", "L", None);
        let lot = [(gid(1), &a, Some(ReceptionMode::Merge))];
        assert!(matches!(
            plan(&lot, &[]),
            Err(AppError::Conflict(ref c)) if c == "no_stock_to_merge"
        ));
    }

    #[test]
    fn the_target_gives_the_mode() {
        assert_eq!(Target::New.mode(), ReceptionMode::New);
        assert_eq!(Target::Stock(Uuid::nil()).mode(), ReceptionMode::Merge);
        assert_eq!(Target::Lot(0).mode(), ReceptionMode::Merge);
    }

    #[test]
    fn without_a_mode_the_proposal_applies() {
        let line = Uuid::from_u128(1);
        assert_eq!(resolve_target(None, Some(line)).unwrap(), Some(line));
        assert_eq!(resolve_target(None, None).unwrap(), None);
    }

    #[test]
    fn new_always_makes_a_new_line() {
        let line = Uuid::from_u128(1);
        assert_eq!(
            resolve_target(Some(ReceptionMode::New), Some(line)).unwrap(),
            None
        );
        assert_eq!(
            resolve_target(Some(ReceptionMode::New), None).unwrap(),
            None
        );
    }

    #[test]
    fn merge_goes_to_the_proposed_line() {
        let line = Uuid::from_u128(1);
        assert_eq!(
            resolve_target(Some(ReceptionMode::Merge), Some(line)).unwrap(),
            Some(line)
        );
    }

    fn stock_line(name: &str, unit: &str, barcode: Option<&str>) -> StockItemRow {
        StockItemRow {
            id: Uuid::from_u128(1),
            group_id: Uuid::nil(),
            created_by: Uuid::nil(),
            name: name.into(),
            category: None,
            quantity: 1.0,
            unit: unit.into(),
            reorder_threshold: None,
            expires_on: None,
            barcode: barcode.map(str::to_string),
        }
    }

    /// 800 g of an article scanned in kilograms enter as 0,8 kg, its name
    /// and date kept (#824).
    #[test]
    fn an_article_named_as_a_scanned_line_enters_in_its_unit() {
        let date = NaiveDate::from_ymd_opt(2026, 12, 10);
        let sugar = Line {
            name: "Sucre en poudre".into(),
            quantity: 800.0,
            unit: "g".into(),
            expires_on: date,
        };
        let stock = [stock_line("sucre en poudre", "kg", Some("3017620422003"))];
        assert_eq!(
            in_scanned_unit(&sugar, &stock),
            Line {
                name: "Sucre en poudre".into(),
                quantity: 0.8,
                unit: "kg".into(),
                expires_on: date,
            }
        );
    }

    /// A line of the same name typed by hand (no barcode), a scanned line of
    /// another name, or a unit that does not convert: the article as it is.
    #[test]
    fn otherwise_the_article_enters_as_it_is() {
        let sugar = article("Sucre en poudre", "g", None);
        for stock in [
            stock_line("Sucre en poudre", "kg", None),
            stock_line("Sucre glace", "kg", Some("3017620422003")),
            stock_line("Sucre en poudre", "L", Some("3017620422003")),
        ] {
            assert_eq!(
                in_scanned_unit(&sugar, std::slice::from_ref(&stock)),
                sugar,
                "{} {}",
                stock.name,
                stock.unit
            );
        }
    }

    #[test]
    fn merge_with_nothing_to_merge_into_is_a_conflict() {
        assert!(matches!(
            resolve_target(Some(ReceptionMode::Merge), None),
            Err(AppError::Conflict(ref c)) if c == "no_stock_to_merge"
        ));
    }

    // -- the article's type (#1137) ------------------------------------------

    use manage_our_home_shared::dto::stocks::TypeGuess;

    fn proposed(tag: &str, from_link: bool) -> Option<ScannedType> {
        let t = taxonomy();
        let label = match t.tag(tag) {
            Some(id) => t.label(id).to_string(),
            None => "Non alimentaire".to_string(),
        };
        Some(ScannedType {
            tag: tag.into(),
            label,
            from_link,
            guess: None,
        })
    }

    fn off(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    /// The article's name's link first, `non-food` included, whether it
    /// merges or not.
    #[test]
    fn the_name_s_link_is_proposed_first() {
        let t = taxonomy();
        let mut links = HashMap::new();
        links.insert(link_key("Pâtes"), "en:pastas".to_string());
        links.insert(link_key("Lessive"), "non-food".to_string());
        let milks = off(&["en:milks", "en:semi-skimmed-milks"]);
        assert_eq!(
            proposed_type(t, &links, " pâtes ", None),
            proposed("en:pastas", true)
        );
        assert_eq!(
            proposed_type(t, &links, "Pâtes", Some(&milks)),
            proposed("en:pastas", true)
        );
        assert_eq!(
            proposed_type(t, &links, "Lessive", None),
            proposed("non-food", true)
        );
    }

    /// Else the type of the stock line it would merge into: its scanned
    /// product's most specific category named in French.
    #[test]
    fn else_the_type_of_the_line_it_merges_into() {
        let t = taxonomy();
        let links = HashMap::new();
        let milks = off(&["en:milks", "en:semi-skimmed-milks"]);
        assert_eq!(
            proposed_type(t, &links, "Lait", Some(&milks)),
            proposed("en:semi-skimmed-milks", false)
        );
        // A link to a category gone from the taxonomy is no link.
        let mut gone = HashMap::new();
        gone.insert(link_key("Lait"), "en:gone".to_string());
        assert_eq!(
            proposed_type(t, &gone, "Lait", Some(&milks)),
            proposed("en:semi-skimmed-milks", false)
        );
    }

    /// Else — no merge, a line not scanned, or categories named in no
    /// French — the type read from its name, to be confirmed: its
    /// category, its suggestion, else « Non alimentaire » (#1138).
    #[test]
    fn else_the_type_read_from_its_name() {
        let t = taxonomy();
        let links = HashMap::new();
        let guessed = |tag: &str, guess| {
            Some(ScannedType {
                guess: Some(guess),
                ..proposed(tag, false).unwrap()
            })
        };
        assert_eq!(
            proposed_type(t, &links, "Pain de mie", None),
            guessed("en:sliced-breads", TypeGuess::Name)
        );
        assert_eq!(
            proposed_type(t, &links, "Car olives vertes", Some(&[])),
            guessed("en:green-olives", TypeGuess::Suggestion)
        );
        assert_eq!(
            proposed_type(t, &links, "Lessive", Some(&off(&["en:ales"]))),
            guessed("non-food", TypeGuess::NonFood)
        );
    }

    #[test]
    fn a_type_sent_is_checked_as_a_link_for_the_name() {
        let t = taxonomy();
        assert_eq!(
            item_link(" Spaghetti n°5 ", Some("en:pastas")).unwrap(),
            Some((
                link_key("Spaghetti n°5"),
                LinkTag::Category(t.tag("en:pastas").unwrap())
            ))
        );
        assert_eq!(
            item_link("Lessive", Some(" non-food ")).unwrap(),
            Some((link_key("Lessive"), LinkTag::NonFood))
        );
        assert_eq!(item_link("Pain", Some("  ")).unwrap(), None);
        assert_eq!(item_link("Pain", None).unwrap(), None);
        assert_eq!(
            bad_request(item_link("Pâtes", Some("en:not-a-category"))),
            "unknown_tag"
        );
        assert_eq!(
            bad_request(item_link(
                &"é".repeat(crate::stocks::ingredient_links::LINK_NAME_MAX + 1),
                Some("en:pastas")
            )),
            "name_too_long"
        );
        assert_eq!(
            bad_request(item_link("!!!", Some("en:pastas"))),
            "name_required"
        );
    }

    /// Only an article that makes a new line writes its type; one name
    /// typed twice keeps the last type.
    #[test]
    fn only_a_new_line_writes_its_type() {
        let t = taxonomy();
        let pastas = (
            link_key("Pâtes"),
            LinkTag::Category(t.tag("en:pastas").unwrap()),
        );
        let spaghetti = (
            link_key("pâtes"),
            LinkTag::Category(t.tag("en:spaghetti").unwrap()),
        );
        let non_food = (link_key("Lessive"), LinkTag::NonFood);
        let milk = (
            link_key("Lait"),
            LinkTag::Category(t.tag("en:milks").unwrap()),
        );
        let a = article("Pâtes", "kg", None);
        let b = article("Riz", "kg", None);
        let c = article("pâtes", "kg", None);
        let d = article("Lessive", "L", None);
        let e = article("Lait", "L", None);
        let f = article("Lait", "L", None);
        let lot = [
            (&a, Some(&pastas), Target::New),
            (&b, None, Target::New),
            (&c, Some(&spaghetti), Target::New),
            (&d, Some(&non_food), Target::New),
            // Added to a stock line, or to the line made above: no link.
            (&e, Some(&milk), Target::Stock(Uuid::from_u128(1))),
            (&f, Some(&milk), Target::Lot(0)),
        ];
        assert_eq!(
            links_to_write(&lot),
            vec![
                (link_key("Pâtes"), "pâtes", spaghetti.1),
                (link_key("Lessive"), "Lessive", LinkTag::NonFood),
            ]
        );
    }
}
