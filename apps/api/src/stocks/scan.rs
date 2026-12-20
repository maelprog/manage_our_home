//! `POST /groups/:id/stock-items/scan` (#402): what a scanned code stands
//! for in this family. Open to any member, like reading the stock, and it
//! writes nothing to the family's stock — adding the article, or adding one
//! to the article that already carries the code, is the page's next request
//! (`POST /groups/:id/stock-items`, or the quantity-only PATCH).
//!
//! The only write is to the Open Food Facts cache (`off_products`), public
//! data that belongs to no family (see migration 0026).
//!
//! `raw` is an EAN/UPC (`barcode`), or a GS1 2D code (#403): a DataMatrix
//! or QR element string, or a GS1 Digital Link URL (`gs1`). Its GTIN then
//! takes the EAN/UPC path, and the date it carries comes back in
//! `expires_on`, for the page to pre-fill — never written here. Without
//! such a date, a known product's category may give one (#404,
//! `shelf_life`), proposed the same way — unless the product is no food:
//! its name linked to `non-food` (#1134, `ingredient_links`), or it falls
//! under Open Food Facts' « Non alimentaire » (#1156, `dated_categories`).
//! A known product also comes with the type the form proposes for the
//! article (#1135, `scanned_type`), else the one its name reads as, to be
//! confirmed (#1138, `product_type`).

use axum::extract::{Path, State};
use axum::Json;
use chrono::Utc;
use manage_our_home_shared::dto::stocks::{ScanRequest, ScanResult, ScannedProduct, ScannedType};
use manage_our_home_shared::validation::auth::paris_day;
use uuid::Uuid;

use crate::auth::session::{scoped_tx, AuthUser};
use crate::error::{AppError, AppResult};
use crate::groups::require_role;
use crate::recipes::suggestions::stock_entry;
use crate::recipes::taxonomy::{taxonomy, Taxonomy};
use crate::stocks::ingredient_links::{family_links, link_key, name_type, LinkTag};
use crate::stocks::{barcode, gs1, openfoodfacts, shelf_life};
use crate::AppState;

#[utoipa::path(
    post,
    path = "/groups/{id}/stock-items/scan",
    tag = "stocks",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
    ),
    request_body = ScanRequest,
    responses(
        (status = 200, description = "What the barcode says: the product, the item already in stock, a proposed expiry", body = ScanResult),
        (status = 422, description = "`invalid_barcode`", body = manage_our_home_shared::dto::auth::ErrorResponse),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn scan_stock_item(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
    Json(body): Json<ScanRequest>,
) -> AppResult<Json<ScanResult>> {
    // The GS1 two-digit years are placed from the Paris day, like
    // `expiry_status`, and a category's shelf life counts from it.
    let today = paris_day(Utc::now());
    let (code, gs1_date) = match barcode::normalize(&body.raw) {
        Some(code) => (code, None),
        None => gs1::read(&body.raw, today)
            .map(|read| (read.code, read.expires_on))
            .ok_or_else(|| AppError::Unprocessable("invalid_barcode".into()))?,
    };
    let weighed = barcode::is_weighed(&code);

    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    require_role(&mut tx, group_id, auth.user_id).await?;
    let existing_item_id = sqlx::query_scalar!(
        "SELECT id FROM stock_items WHERE group_id = $1 AND barcode = $2",
        group_id,
        code,
    )
    .fetch_optional(&mut *tx)
    .await?;
    // The family's links, for a product its name's link says is no food
    // (#1134): only when a product record is to be read.
    let asks_product = !weighed && existing_item_id.is_none();
    let links = if asks_product {
        family_links(&mut tx, group_id).await?
    } else {
        Default::default()
    };
    tx.commit().await?;

    // An article already carrying the code needs no product record: the page
    // offers to add one to it. A weighing label has no record anywhere.
    let product = if !asks_product {
        None
    } else {
        product_for(&state, &code).await?
    };

    // ...but what one pack weighs, if a scan ever cached it: the page adds
    // that rather than one (#807). The cache only, fresh or not — the size
    // of a product hardly changes, and Open Food Facts stays unasked.
    let existing_pack_size = match existing_item_id {
        Some(_) => cached_pack_size(&state, &code).await?,
        None => None,
    };

    // A product that is no food gets no date from its category; a GS1
    // date is its own and stays.
    let link = product
        .as_ref()
        .and_then(|p| links.get(&link_key(&p.name)))
        .map(String::as_str);
    let categories_tags = dated_categories(taxonomy(), link, product.as_ref());
    let proposed = shelf_life::proposed_expiry(gs1_date, categories_tags, today);
    let (item_type, unmatched_category) = match &product {
        Some(p) => product_type(taxonomy(), link, &p.categories_tags, &p.name),
        None => (None, None),
    };

    Ok(Json(ScanResult {
        code: Some(code),
        weighed,
        product,
        existing_item_id,
        existing_pack_size,
        expires_on: proposed.as_ref().map(|p| p.on),
        expires_on_source: proposed.as_ref().map(|p| p.source),
        expires_on_category: proposed.and_then(|p| p.category).map(str::to_string),
        item_type,
        unmatched_category,
    }))
}

/// The pack size the cache holds for `code`, whatever its age, without
/// asking Open Food Facts. The query is `product_for`'s, word for word, so
/// that both share one entry of the offline query cache (`.sqlx`).
async fn cached_pack_size(state: &AppState, code: &str) -> AppResult<Option<String>> {
    let cached = sqlx::query!(
        "SELECT name, quantity, categories_tags, fetched_at FROM off_products WHERE code = $1",
        code,
    )
    .fetch_optional(&state.db)
    .await?;
    Ok(cached.and_then(|row| row.quantity))
}

/// The product behind `code`: from the cache while it is fresh, else from
/// Open Food Facts, whose definite answers (a product, or none) are cached.
/// Open Food Facts failing or being throttled is not an error of the scan:
/// the answer is the expired record if there is one, else "no product",
/// and the page offers the manual form.
async fn product_for(state: &AppState, code: &str) -> AppResult<Option<ScannedProduct>> {
    // Outside the family's transaction: no row here belongs to a family, and
    // the call below may take up to `outbound_http::REQUEST_TIMEOUT`, which
    // no transaction should be held open across.
    let cached = sqlx::query!(
        "SELECT name, quantity, categories_tags, fetched_at FROM off_products WHERE code = $1",
        code,
    )
    .fetch_optional(&state.db)
    .await?;
    let mut stale = None;
    if let Some(row) = cached {
        let fresh = openfoodfacts::is_fresh(row.fetched_at, row.name.is_some(), Utc::now());
        let product = row.name.map(|name| ScannedProduct {
            name,
            quantity: row.quantity,
            categories_tags: row.categories_tags,
        });
        if fresh {
            return Ok(product);
        }
        stale = product;
    }

    match openfoodfacts::fetch(&state.openfoodfacts_base_url, code, &state.off_throttle).await {
        Ok(product) => {
            let (name, quantity, tags) = match &product {
                Some(p) => (
                    Some(p.name.as_str()),
                    p.quantity.as_deref(),
                    p.categories_tags.clone(),
                ),
                None => (None, None, Vec::new()),
            };
            sqlx::query!(
                r#"
                INSERT INTO off_products (code, name, quantity, categories_tags, fetched_at)
                VALUES ($1, $2, $3, $4, now())
                ON CONFLICT (code) DO UPDATE SET
                    name = EXCLUDED.name,
                    quantity = EXCLUDED.quantity,
                    categories_tags = EXCLUDED.categories_tags,
                    fetched_at = EXCLUDED.fetched_at
                "#,
                code,
                name,
                quantity,
                &tags,
            )
            .execute(&state.db)
            .await?;
            Ok(product)
        }
        // An expired record still beats no record at all.
        Err(_) => Ok(stale),
    }
}

/// The categories a scanned `product` may take a date from (#404): none
/// for a product that is no food (#1156, user arbitration of 2026-12-18),
/// as the recipes read it (`suggestions::stock_entry`) — its name's `link`
/// to `non-food` (#1134), or to Open Food Facts' « Non alimentaire »
/// (`en:non-food-products`) or what descends from it; without a link, its
/// own categories under that one.
pub(crate) fn dated_categories<'a>(
    taxonomy: &Taxonomy,
    link: Option<&str>,
    product: Option<&'a ScannedProduct>,
) -> &'a [String] {
    product
        .filter(|p| !stock_entry(taxonomy, &p.name, link, &p.categories_tags).non_food)
        .map(|p| p.categories_tags.as_slice())
        .unwrap_or_default()
}

/// The type the form proposes for a scanned product of that `name` (#1138):
/// [`scanned_type`]'s, else the one read from its name, to be confirmed
/// (`name_type`: its category, its suggestion, else « Non alimentaire »);
/// the category without equivalent is still named.
pub(crate) fn product_type(
    taxonomy: &Taxonomy,
    link: Option<&str>,
    categories: &[String],
    name: &str,
) -> (Option<ScannedType>, Option<String>) {
    match scanned_type(taxonomy, link, categories) {
        (None, unmatched) => (Some(name_type(taxonomy, name)), unmatched),
        found => found,
    }
}

/// The type the form proposes for a scanned product (#1135), and the
/// category it names when it finds none: the family's `link` for the
/// product's name first (a category the taxonomy still has, or
/// `non-food`) — the article gets it anyway, and proposing another would
/// replace the family's choice once saved; else the most specific of its
/// Open Food Facts `categories` the taxonomy knows by a French name, the
/// one with the most ancestors (the later one on a tie: Open Food Facts
/// lists from the broadest) — a nameless one (`en:ales`) would leave the
/// field empty and write no link; else no type, and the last category, as
/// Open Food Facts writes it, for the form to say it has no equivalent.
pub(crate) fn scanned_type(
    taxonomy: &Taxonomy,
    link: Option<&str>,
    categories: &[String],
) -> (Option<ScannedType>, Option<String>) {
    if let Some(tag) = link.and_then(|id| LinkTag::parse(taxonomy, id)) {
        let proposed = ScannedType {
            tag: tag.id(taxonomy).to_string(),
            label: tag.label(taxonomy).to_string(),
            from_link: true,
            guess: None,
        };
        return (Some(proposed), None);
    }
    // `max_by_key` keeps the last of the deepest.
    let deepest = categories
        .iter()
        .filter_map(|id| taxonomy.tag(id))
        .filter(|&tag| !taxonomy.label(tag).is_empty())
        .max_by_key(|&tag| taxonomy.ancestors_or_self(tag).len());
    match deepest {
        Some(tag) => {
            let proposed = ScannedType {
                tag: taxonomy.id(tag).to_string(),
                label: taxonomy.label(tag).to_string(),
                from_link: false,
                guess: None,
            };
            (Some(proposed), None)
        }
        None => (None, categories.last().cloned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stocks::ingredient_links::{NON_FOOD, NON_FOOD_PRODUCTS};

    fn tags(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    fn proposed(tag: &str, from_link: bool) -> Option<ScannedType> {
        let t = taxonomy();
        let label = match t.tag(tag) {
            Some(id) => t.label(id).to_string(),
            None => "Non alimentaire".to_string(),
        };
        Some(ScannedType {
            tag: tag.to_string(),
            label,
            from_link,
            guess: None,
        })
    }

    #[test]
    fn the_most_specific_known_category_is_proposed() {
        let categories = tags(&[
            "en:plant-based-foods-and-beverages",
            "en:plant-based-foods",
            "en:spaghetti",
            "en:pastas",
            "en:not-in-the-taxonomy",
        ]);
        assert_eq!(
            scanned_type(taxonomy(), None, &categories),
            (proposed("en:spaghetti", false), None)
        );
    }

    #[test]
    fn on_a_tie_the_later_category_wins() {
        let categories = tags(&["en:spreads", "en:pastas-and-dumplings"]);
        assert_eq!(
            scanned_type(taxonomy(), None, &categories),
            (proposed("en:pastas-and-dumplings", false), None)
        );
    }

    #[test]
    fn the_family_s_link_comes_before_the_categories() {
        let categories = tags(&["en:spaghetti"]);
        assert_eq!(
            scanned_type(taxonomy(), Some("en:sweet-spreads"), &categories),
            (proposed("en:sweet-spreads", true), None)
        );
        assert_eq!(
            scanned_type(taxonomy(), Some(NON_FOOD), &categories),
            (proposed(NON_FOOD, true), None)
        );
        // A link to a category the taxonomy no longer has is no link.
        assert_eq!(
            scanned_type(taxonomy(), Some("en:gone"), &categories),
            (proposed("en:spaghetti", false), None)
        );
    }

    #[test]
    fn a_category_without_a_french_name_is_passed_over() {
        // `en:ales` is deeper than `en:beers` but has no French name: the
        // field would show nothing, and saving would write no link.
        let categories = tags(&[
            "en:beverages",
            "en:alcoholic-beverages",
            "en:beers",
            "en:ales",
        ]);
        assert_eq!(taxonomy().label(taxonomy().tag("en:ales").unwrap()), "");
        assert_eq!(
            scanned_type(taxonomy(), None, &categories),
            (proposed("en:beers", false), None)
        );
        // Only nameless ones: no type, and the last is named as unmatched.
        let categories = tags(&["en:ales"]);
        assert_eq!(
            scanned_type(taxonomy(), None, &categories),
            (None, Some("en:ales".to_string()))
        );
    }

    /// #1138: without a type from the link or the categories, the one read
    /// from the product's name, to be confirmed; the category without
    /// equivalent is still named.
    #[test]
    fn else_the_product_s_name_proposes_its_type() {
        use manage_our_home_shared::dto::stocks::TypeGuess;
        let t = taxonomy();
        let guessed = |tag: &str, guess| {
            Some(ScannedType {
                guess: Some(guess),
                ..proposed(tag, false).unwrap()
            })
        };
        assert_eq!(
            product_type(t, None, &[], "Lait demi-écrémé Lactel"),
            (guessed("en:semi-skimmed-milks", TypeGuess::Name), None)
        );
        assert_eq!(
            product_type(t, None, &tags(&["en:ales"]), "Brasserie des olives vertes"),
            (
                guessed("en:green-olives", TypeGuess::Suggestion),
                Some("en:ales".to_string())
            )
        );
        assert_eq!(
            product_type(t, None, &[], "Ariel Pods"),
            (guessed(NON_FOOD, TypeGuess::NonFood), None)
        );
        // The link and the categories come first, as before.
        assert_eq!(
            product_type(t, None, &tags(&["en:spaghetti"]), "Ariel Pods"),
            (proposed("en:spaghetti", false), None)
        );
        assert_eq!(
            product_type(t, Some(NON_FOOD), &[], "Lait"),
            (proposed(NON_FOOD, true), None)
        );
    }

    /// #1156 (debt of #1138): a product that is no food gets no date from
    /// its categories, whether its name's link says so (`non-food`, or
    /// Open Food Facts' « Non alimentaire ») or its own categories do —
    /// user arbitration of 2026-12-18.
    #[test]
    fn a_product_that_is_no_food_gets_no_date_from_its_categories() {
        let t = taxonomy();
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        let product = |categories: &[&str]| ScannedProduct {
            name: "Riz long".to_string(),
            quantity: None,
            categories_tags: tags(categories),
        };
        let dated = |link: Option<&str>, p: &ScannedProduct| {
            shelf_life::proposed_expiry(None, dated_categories(t, link, Some(p)), today)
        };
        let rice = product(&["en:cereals-and-their-products", "en:rices"]);
        assert!(dated(None, &rice).is_some());
        assert!(dated(Some("en:rices"), &rice).is_some());
        // Linked as no food: `non-food`, or the taxonomy's own category.
        assert_eq!(dated(Some(NON_FOOD), &rice), None);
        assert_eq!(dated(Some(NON_FOOD_PRODUCTS), &rice), None);
        // Scanned as no food, a food category beside it or not.
        let soap = product(&["en:rices", "en:non-food-products"]);
        assert_eq!(dated(None, &soap), None);
        assert_eq!(dated_categories(t, None, Some(&soap)), &[] as &[String]);
        // The family's link to a food comes first, as for the type.
        assert!(dated(Some("en:rices"), &soap).is_some());
        // No product, no categories.
        assert_eq!(dated_categories(t, None, None), &[] as &[String]);
    }

    #[test]
    fn without_a_known_category_the_last_one_is_named() {
        let categories = tags(&["en:foo", "fr:pate-de-noisettes"]);
        assert_eq!(
            scanned_type(taxonomy(), None, &categories),
            (None, Some("fr:pate-de-noisettes".to_string()))
        );
        assert_eq!(scanned_type(taxonomy(), None, &[]), (None, None));
    }
}
