//! A family's manual links from an article's name to an ingredient
//! category (#903): « mon p'tit plaisir » → `en:fermented-creams`.
//!
//! An article typed by hand, or scanned without a useful Open Food Facts
//! category, whose name the taxonomy does not know, has no category: it
//! covers no recipe by category (`recipes::suggestions::stock_entry`). A
//! link gives it one. It is keyed on the article's name as [`link_key`]
//! reads it, so one link holds for every line of that name, present and to
//! come, and deleting an article leaves it in place.
//!
//! Any member may set or replace a link, as anyone may adjust a quantity
//! (#39); deleting one is for its creator, or an admin or the owner. A
//! family holds at most [`LINKS_MAX`] links. The candidates for the
//! category are those `POST /taxonomy/search` answers (#819): the French
//! names, by prefix, accents folded. One more value, outside the taxonomy,
//! says an article is no food: [`NON_FOOD`] (#1134).

use std::collections::HashMap;

use axum::extract::{Path, State};
use axum::response::IntoResponse;
use axum::{http::StatusCode, Json};
use chrono::{DateTime, Utc};
use manage_our_home_shared::dto::stocks::{
    ScannedType, TypeGuess, TypeProposal, TypeProposalRequest,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::session::{scoped_tx, AuthUser};
use crate::error::{AppError, AppResult};
use crate::groups::require_role;
use crate::receipts::recognise::{abbreviations, recognise_with, Confidence};
use crate::recipes::suggestions::stock_entry;
use crate::recipes::taxonomy::{normalize, taxonomy, TagId, Taxonomy};
use crate::stocks::can_modify;
use crate::AppState;

/// The most links a family holds. Since #1135 every article added or
/// edited with a type writes the link of its name, the scan's proposal
/// included, and a link outlives its article: the links count the distinct
/// names a family ever typed, where its stock holds on the order of a
/// hundred at a time. 1 000 leaves years of that; the bound itself is set
/// by memory. Every display of `/stocks/new` and `/stocks/:id/edit` reads
/// the whole list (`GET …/ingredient-links`, for the datalist), and the
/// stock loaders hold every key ([`family_links`]). A link weighs at most
/// about 1.6 KB in that answer (a name of [`LINK_NAME_MAX`] characters each
/// escaped to 6 bytes, the taxonomy's longest id, 127 bytes, and French
/// name, 144 bytes): 1 000 make an answer of about 1.6 MB, a few MiB once
/// parsed, against the tens of MiB the api (256 Mi) and web (448 Mi) pods
/// keep beyond the worst cases their limits count
/// (`apps/manage-our-home/base/{api,web}.yaml`, branch `deploy`). Replacing
/// a link never counts.
pub const LINKS_MAX: i64 = 1000;

/// The link that says an article is no food (#1134): lessive, piles. Not
/// an Open Food Facts id — those all read `en:…` — so never mistaken for a
/// category, and `POST /taxonomy/search` never answers it: the caller adds
/// it to the candidates, as [`ItemIngredient::non_food`] gives it. An
/// article so linked has no category, covers no recipe, not even by its
/// name (`suggestions::stock_entry`), and is settled: its page no longer
/// asks which ingredient it is.
pub const NON_FOOD: &str = "non-food";

/// Open Food Facts' own « Non alimentaire », which `POST /taxonomy/search`
/// answers like any category (#1138, debt of #1134): an article linked to
/// it, or to a category that descends from it, or scanned as one, is no
/// food either, as if linked to [`NON_FOOD`] (`suggestions::stock_entry`).
pub const NON_FOOD_PRODUCTS: &str = "en:non-food-products";

/// [`NON_FOOD`]'s label.
pub const NON_FOOD_LABEL: &str = "Non alimentaire";

/// What a link points to: a category of the taxonomy, or [`NON_FOOD`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum LinkTag {
    NonFood,
    Category(TagId),
}

impl LinkTag {
    /// The link's value as stored, read as written: [`NON_FOOD`] exactly,
    /// or a category id the taxonomy has. `None` for anything else.
    pub(crate) fn parse(taxonomy: &Taxonomy, id: &str) -> Option<Self> {
        if id == NON_FOOD {
            return Some(LinkTag::NonFood);
        }
        taxonomy.tag(id).map(LinkTag::Category)
    }

    /// The value stored.
    pub(crate) fn id(self, taxonomy: &Taxonomy) -> &str {
        match self {
            LinkTag::NonFood => NON_FOOD,
            LinkTag::Category(tag) => taxonomy.id(tag),
        }
    }

    /// The French name shown.
    pub(crate) fn label(self, taxonomy: &Taxonomy) -> &str {
        match self {
            LinkTag::NonFood => NON_FOOD_LABEL,
            LinkTag::Category(tag) => taxonomy.label(tag),
        }
    }
}

/// The type proposed from what `recognise` read (#1138): the category, as
/// sure as `sure` says (`None` for a ticket's label that names it whole),
/// always a [`TypeGuess::Suggestion`] for a suggestion; else — no category,
/// or one named in no French, which the field could not show —
/// « Non alimentaire » ([`NON_FOOD`]) by default. Never imposed: the forms
/// show it to be confirmed or changed.
pub(crate) fn guessed_type(
    taxonomy: &Taxonomy,
    category: Option<TagId>,
    confidence: Confidence,
    sure: Option<TypeGuess>,
) -> ScannedType {
    let (tag, guess) = match category.filter(|&tag| !taxonomy.label(tag).is_empty()) {
        Some(tag) if confidence == Confidence::Suggestion => {
            (LinkTag::Category(tag), Some(TypeGuess::Suggestion))
        }
        Some(tag) => (LinkTag::Category(tag), sure),
        None => (LinkTag::NonFood, Some(TypeGuess::NonFood)),
    };
    ScannedType {
        tag: tag.id(taxonomy).to_string(),
        label: tag.label(taxonomy).to_string(),
        from_link: false,
        guess,
    }
}

/// The type proposed from an article's name alone (#1138), as a ticket's
/// label is read (`receipts::recognise`): its category, its suggestion,
/// else « Non alimentaire » ([`guessed_type`]).
pub(crate) fn name_type(taxonomy: &Taxonomy, name: &str) -> ScannedType {
    let r = recognise_with(taxonomy, abbreviations(), name);
    guessed_type(taxonomy, r.category, r.confidence, Some(TypeGuess::Name))
}

/// The longest article name a link takes, in characters (the column's
/// `CHECK`, migration 0064).
pub const LINK_NAME_MAX: usize = 200;

/// Advisory lock class of the per-family bound (`pg_advisory_xact_lock`'s
/// first key): two links created at once take turns, so the count cannot
/// let both through past [`LINKS_MAX`].
const LINKS_LOCK: i32 = 903;

/// The key a link is stored under, and the one every stock line of the
/// family is looked up by: the name as the taxonomy reads one, accents
/// kept ([`normalize`]: case, `œ`/`æ`, plurals, `de`/`du`/`des`, a
/// leading article, every non-alphanumeric character a word break).
/// « Mon p’tit plaisir » and « mon P'tit  plaisirs » share it; « Pâtés »
/// and « Pâtes » do not. Empty when the name holds no word.
pub(crate) fn link_key(name: &str) -> String {
    normalize(name, false)
}

/// A link's name and category, checked: the name trimmed, its key, and
/// what it points to. Codes: `name_required` (no word in the name),
/// `name_too_long` (over [`LINK_NAME_MAX`] characters), `unknown_tag`
/// (neither [`NON_FOOD`] nor a category the taxonomy has).
pub(crate) fn validate_link<'a>(
    taxonomy: &Taxonomy,
    name: &'a str,
    tag: &str,
) -> Result<(&'a str, String, LinkTag), &'static str> {
    let name = name.trim();
    let key = link_key(name);
    if key.is_empty() {
        return Err("name_required");
    }
    if name.chars().count() > LINK_NAME_MAX {
        return Err("name_too_long");
    }
    let tag = LinkTag::parse(taxonomy, tag).ok_or("unknown_tag")?;
    Ok((name, key, tag))
}

/// The family's links, key → category id, for the stock loaders
/// (`suggestions::tagged_stock`).
pub(crate) async fn family_links(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    group_id: Uuid,
) -> AppResult<HashMap<String, String>> {
    Ok(sqlx::query!(
        "SELECT name_key, tag FROM ingredient_links WHERE group_id = $1",
        group_id,
    )
    .fetch_all(&mut **tx)
    .await?
    .into_iter()
    .map(|r| (r.name_key, r.tag))
    .collect())
}

/// Takes the family's turn on its links ([`LINKS_LOCK`]) until the
/// transaction ends: two writers cannot both pass the bound.
async fn lock_links(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    group_id: Uuid,
) -> AppResult<()> {
    sqlx::query!(
        "SELECT pg_advisory_xact_lock($1, hashtext($2::text))",
        LINKS_LOCK,
        group_id.to_string(),
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Sets the link of `key` to `tag`, written `name`, by `user_id`, who
/// becomes its creator.
async fn upsert_link(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    group_id: Uuid,
    key: &str,
    name: &str,
    tag: &str,
    user_id: Uuid,
) -> AppResult<LinkRow> {
    Ok(sqlx::query_as!(
        LinkRow,
        r#"INSERT INTO ingredient_links (group_id, name_key, name, tag, created_by)
           VALUES ($1, $2, $3, $4, $5)
           ON CONFLICT (group_id, name_key) DO UPDATE
           SET name = EXCLUDED.name, tag = EXCLUDED.tag,
               created_by = EXCLUDED.created_by, updated_at = now()
           RETURNING name, tag, created_by, updated_at"#,
        group_id,
        key,
        name,
        tag,
        user_id,
    )
    .fetch_one(&mut **tx)
    .await?)
}

/// Writes the links an import of a till receipt gives (#1136), keyed and
/// checked (`receipts::import::links_to_write`), as
/// `put_ingredient_link` writes one, within the import's transaction:
/// `link_limit_reached` when the names not linked yet would take the
/// family past [`LINKS_MAX`]. A link that already points to its type is
/// left as it is, its creator with it.
pub(crate) async fn put_links(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    group_id: Uuid,
    user_id: Uuid,
    links: &[(String, &str, LinkTag)],
) -> AppResult<()> {
    if links.is_empty() {
        return Ok(());
    }
    lock_links(tx, group_id).await?;
    let held = family_links(tx, group_id).await?;
    let new = links
        .iter()
        .filter(|(key, ..)| !held.contains_key(key))
        .count();
    if (held.len() + new) as i64 > LINKS_MAX {
        return Err(AppError::Conflict("link_limit_reached".into()));
    }
    let taxonomy = taxonomy();
    for (key, name, tag) in links {
        let tag = tag.id(taxonomy);
        if held.get(key).map(String::as_str) != Some(tag) {
            upsert_link(tx, group_id, key, name, tag, user_id).await?;
        }
    }
    Ok(())
}

/// `PUT /groups/{id}/ingredient-links/{name}` body.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct PutIngredientLinkRequest {
    /// An Open Food Facts category id the taxonomy has (`en:fermented-creams`),
    /// as `POST /taxonomy/search` answers it, or `non-food` (#1134): the
    /// article is no food.
    pub tag: String,
}

/// A link as the API shows it.
#[derive(Serialize, utoipa::ToSchema)]
pub struct IngredientLink {
    /// The article's name, as the last link set for it wrote it.
    pub name: String,
    /// The category id, or `non-food` (#1134).
    pub tag: String,
    /// The category's French name, « Non alimentaire » for `non-food`;
    /// empty when the taxonomy no longer has the category (the link then
    /// gives no category).
    pub label: String,
    /// Who set the link last: the one who, with admins and the owner, may
    /// delete it.
    pub created_by: Uuid,
    pub updated_at: DateTime<Utc>,
}

/// `GET /groups/{id}/ingredient-links` answer.
#[derive(Serialize, utoipa::ToSchema)]
pub struct IngredientLinkList {
    /// By name.
    pub links: Vec<IngredientLink>,
}

/// What an article counts as for the recipes (#904), for its page: whether
/// it has a category at all, and the family's link for its name.
#[derive(Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct ItemIngredient {
    /// Whether the article is settled: it has a category, through the
    /// family's link for its name, its scanned product's or its name's
    /// (`suggestions::stock_entry`), or its name's link says it is no food
    /// (`non-food`, #1134). Otherwise it covers no recipe by category: the
    /// page offers to link it.
    pub recognized: bool,
    /// The family's link for the article's name, when the taxonomy knows
    /// its category, or when it is `non-food`.
    pub link: Option<ItemLink>,
    /// The value that says the article is no food, for the page to offer
    /// beside what `POST /taxonomy/search` finds, which never answers it
    /// (#1134). The same for every article.
    pub non_food: LinkChoice,
}

/// A value a link may take, and its label.
#[derive(Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct LinkChoice {
    pub tag: String,
    pub label: String,
}

impl LinkChoice {
    /// [`NON_FOOD`] and its label.
    pub(crate) fn non_food() -> Self {
        LinkChoice {
            tag: NON_FOOD.to_string(),
            label: NON_FOOD_LABEL.to_string(),
        }
    }
}

/// The link an article's name has, as its page shows it.
#[derive(Debug, PartialEq, Serialize, utoipa::ToSchema)]
pub struct ItemLink {
    /// The category id, or `non-food`.
    pub tag: String,
    /// The category's French name, « Non alimentaire » for `non-food`.
    pub label: String,
    /// Who set the link last: with admins and the owner, the one who may
    /// delete it.
    pub created_by: Uuid,
}

/// An article's [`ItemIngredient`], from its name, the family's link for
/// that name (category id and author) and its scanned product's
/// categories. A link to a category the taxonomy no longer has is no link;
/// a `non-food` one settles the article without a category.
pub(crate) fn item_ingredient(
    taxonomy: &Taxonomy,
    name: &str,
    link: Option<(&str, Uuid)>,
    off_categories: &[String],
) -> ItemIngredient {
    let link = link.and_then(|(id, created_by)| {
        let tag = LinkTag::parse(taxonomy, id)?;
        Some(ItemLink {
            tag: tag.id(taxonomy).to_string(),
            label: tag.label(taxonomy).to_string(),
            created_by,
        })
    });
    let entry = stock_entry(
        taxonomy,
        name,
        link.as_ref().map(|l| l.tag.as_str()),
        off_categories,
    );
    ItemIngredient {
        recognized: entry.non_food || !entry.tags.is_empty(),
        link,
        non_food: LinkChoice::non_food(),
    }
}

/// What an article counts as for the recipes (#904): whether it has a
/// category, and the family's link for its name. For the article's page,
/// which offers to link an article without a category, or shows the link
/// with « Changer ».
#[utoipa::path(
    get,
    path = "/groups/{id}/stock-items/{item_id}/ingredient",
    tag = "stocks",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
        ("item_id" = uuid::Uuid, Path, description = "Stock item id"),
    ),
    responses(
        (status = 200, description = "The article's category, and its name's link", body = ItemIngredient),
        (status = 404, description = "`not_found`", body = manage_our_home_shared::dto::auth::ErrorResponse),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn get_item_ingredient(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((group_id, item_id)): Path<(Uuid, Uuid)>,
) -> AppResult<impl IntoResponse> {
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    require_role(&mut tx, group_id, auth.user_id).await?;
    let item = sqlx::query!(
        "SELECT name, barcode FROM stock_items WHERE group_id = $1 AND id = $2",
        group_id,
        item_id,
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    // `off_products` is the public Open Food Facts cache (no RLS, see
    // migration 0026), as in `suggestions::tagged_stock`.
    let found = sqlx::query!(
        r#"SELECT l.tag AS "tag?", l.created_by AS "created_by?",
                  o.categories_tags AS "categories_tags?"
           FROM (SELECT 1) AS one
           LEFT JOIN ingredient_links l ON l.group_id = $1 AND l.name_key = $2
           LEFT JOIN off_products o ON o.code = $3"#,
        group_id,
        link_key(&item.name),
        item.barcode,
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    let link = found.tag.as_deref().zip(found.created_by);
    Ok(Json(item_ingredient(
        taxonomy(),
        &item.name,
        link,
        &found.categories_tags.unwrap_or_default(),
    )))
}

/// The type the article form proposes for a name as it is typed (#1138):
/// the family's link for it, else the one read from it (`name_type`): its
/// category, its suggestion, else « Non alimentaire », to be confirmed.
/// None for a blank name, or one past [`LINK_NAME_MAX`], which no link
/// takes. Open to any member, as reading the links.
#[utoipa::path(
    post,
    path = "/groups/{id}/type-proposal",
    tag = "stocks",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
    ),
    request_body = TypeProposalRequest,
    responses(
        (status = 200, description = "The type proposed for the name", body = TypeProposal),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn propose_type(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
    Json(body): Json<TypeProposalRequest>,
) -> AppResult<impl IntoResponse> {
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    require_role(&mut tx, group_id, auth.user_id).await?;
    let name = body.name.trim();
    let key = link_key(name);
    if key.is_empty() || name.chars().count() > LINK_NAME_MAX {
        tx.commit().await?;
        return Ok(Json(TypeProposal { item_type: None }));
    }
    let linked = sqlx::query_scalar!(
        "SELECT tag FROM ingredient_links WHERE group_id = $1 AND name_key = $2",
        group_id,
        key,
    )
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    let taxonomy = taxonomy();
    let item_type = match linked
        .as_deref()
        .and_then(|id| LinkTag::parse(taxonomy, id))
    {
        Some(tag) => ScannedType {
            tag: tag.id(taxonomy).to_string(),
            label: tag.label(taxonomy).to_string(),
            from_link: true,
            guess: None,
        },
        None => name_type(taxonomy, name),
    };
    Ok(Json(TypeProposal {
        item_type: Some(item_type),
    }))
}

struct LinkRow {
    name: String,
    tag: String,
    created_by: Uuid,
    updated_at: DateTime<Utc>,
}

impl From<LinkRow> for IngredientLink {
    fn from(r: LinkRow) -> Self {
        let taxonomy = taxonomy();
        IngredientLink {
            label: LinkTag::parse(taxonomy, &r.tag)
                .map(|t| t.label(taxonomy).to_string())
                .unwrap_or_default(),
            name: r.name,
            tag: r.tag,
            created_by: r.created_by,
            updated_at: r.updated_at,
        }
    }
}

#[utoipa::path(
    get,
    path = "/groups/{id}/ingredient-links",
    tag = "stocks",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
    ),
    responses(
        (status = 200, description = "The family's links, by name", body = IngredientLinkList),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn list_ingredient_links(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(group_id): Path<Uuid>,
) -> AppResult<impl IntoResponse> {
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    require_role(&mut tx, group_id, auth.user_id).await?;
    let links = sqlx::query_as!(
        LinkRow,
        r#"SELECT name, tag, created_by, updated_at FROM ingredient_links
           WHERE group_id = $1 ORDER BY name, name_key"#,
        group_id,
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(IngredientLink::from)
    .collect();
    tx.commit().await?;
    Ok(Json(IngredientLinkList { links }))
}

/// Links every stock line of the family named `name` (as [`link_key`]
/// reads it) to a category, or replaces the category it had. Open to any
/// member; whoever sets it becomes its creator.
#[utoipa::path(
    put,
    path = "/groups/{id}/ingredient-links/{name}",
    tag = "stocks",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
        ("name" = String, Path, description = "The article's name, percent-encoded"),
    ),
    request_body = PutIngredientLinkRequest,
    responses(
        (status = 200, description = "The link, as stored", body = IngredientLink),
        (status = 400, description = "`name_required`, `name_too_long` or `unknown_tag`", body = manage_our_home_shared::dto::auth::ErrorResponse),
        (status = 409, description = "`link_limit_reached`", body = manage_our_home_shared::dto::auth::ErrorResponse),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn put_ingredient_link(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((group_id, name)): Path<(Uuid, String)>,
    Json(body): Json<PutIngredientLinkRequest>,
) -> AppResult<impl IntoResponse> {
    let taxonomy = taxonomy();
    let (name, key, tag) = validate_link(taxonomy, &name, &body.tag)
        .map_err(|code| AppError::BadRequest(code.into()))?;
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    require_role(&mut tx, group_id, auth.user_id).await?;

    lock_links(&mut tx, group_id).await?;
    let held = sqlx::query!(
        r#"SELECT count(*) AS "count!", coalesce(bool_or(name_key = $2), false) AS "replaces!"
           FROM ingredient_links WHERE group_id = $1"#,
        group_id,
        key,
    )
    .fetch_one(&mut *tx)
    .await?;
    if !held.replaces && held.count >= LINKS_MAX {
        return Err(AppError::Conflict("link_limit_reached".into()));
    }

    let link = upsert_link(
        &mut tx,
        group_id,
        &key,
        name,
        tag.id(taxonomy),
        auth.user_id,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(IngredientLink::from(link)))
}

/// Deletes the link of `name` (as [`link_key`] reads it): its creator, an
/// admin or the owner. The stock lines of that name keep their rows and
/// fall back to their own categories.
#[utoipa::path(
    delete,
    path = "/groups/{id}/ingredient-links/{name}",
    tag = "stocks",
    params(
        ("id" = uuid::Uuid, Path, description = "Group id"),
        ("name" = String, Path, description = "The article's name, percent-encoded"),
    ),
    responses(
        (status = 204, description = "Link deleted"),
        (status = 404, description = "`not_found`", body = manage_our_home_shared::dto::auth::ErrorResponse),
        crate::api_docs::MemberErrors,
    ),
    security(("session_cookie" = [])),
)]
pub async fn delete_ingredient_link(
    State(state): State<AppState>,
    auth: AuthUser,
    Path((group_id, name)): Path<(Uuid, String)>,
) -> AppResult<impl IntoResponse> {
    let key = link_key(&name);
    let mut tx = scoped_tx(&state.db, group_id, auth.user_id).await?;
    let role = require_role(&mut tx, group_id, auth.user_id).await?;
    let created_by = sqlx::query_scalar!(
        "SELECT created_by FROM ingredient_links WHERE group_id = $1 AND name_key = $2",
        group_id,
        key,
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    // The issue's bar, creator or admin/owner: not the family's
    // `stocks_edit` threshold, which is about the articles themselves.
    if !can_modify(&role, "admin", created_by == auth.user_id) {
        return Err(AppError::Forbidden);
    }
    sqlx::query!(
        "DELETE FROM ingredient_links WHERE group_id = $1 AND name_key = $2",
        group_id,
        key,
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_folds_case_spaces_apostrophes_and_plurals() {
        let key = link_key("Mon p'tit plaisir");
        assert_eq!(key, "mon p tit plaisir");
        for same in [
            "  mon P’tit   plaisir ",
            "Mon p'tit plaisirs",
            "MON P-TIT PLAISIR",
        ] {
            assert_eq!(link_key(same), key, "{same:?}");
        }
    }

    #[test]
    fn the_key_keeps_accents_and_words() {
        // Accents kept: « pâtés » is not « pâtes ».
        assert_ne!(link_key("Pâtés"), link_key("Pâtes"));
        assert_eq!(link_key("Crème"), "crème");
        assert_ne!(link_key("Crème"), link_key("Creme"));
        // A different word is a different article.
        assert_ne!(link_key("Mon p'tit plaisir"), link_key("Mon gros plaisir"));
        // Ligatures and a leading article.
        assert_eq!(link_key("L'Œuf du jour"), link_key("oeuf jour"));
    }

    #[test]
    fn the_key_of_a_name_without_a_word_is_empty() {
        assert_eq!(link_key(""), "");
        assert_eq!(link_key("  - ' "), "");
        assert_eq!(link_key("de"), "");
    }

    // -- item_ingredient (#904) -------------------------------------------

    fn uid() -> Uuid {
        Uuid::from_u128(7)
    }

    #[test]
    fn a_name_the_taxonomy_does_not_know_has_no_category() {
        assert_eq!(
            item_ingredient(taxonomy(), "Mon p'tit plaisir", None, &[]),
            ItemIngredient {
                recognized: false,
                link: None,
                non_food: LinkChoice::non_food(),
            }
        );
    }

    #[test]
    fn a_name_the_taxonomy_knows_is_recognized_without_a_link() {
        assert_eq!(
            item_ingredient(taxonomy(), "Lait demi-écrémé", None, &[]),
            ItemIngredient {
                recognized: true,
                link: None,
                non_food: LinkChoice::non_food(),
            }
        );
    }

    #[test]
    fn a_scanned_product_s_category_is_recognized() {
        let off = vec!["en:fermented-creams".to_string()];
        assert!(item_ingredient(taxonomy(), "Mon p'tit plaisir", None, &off).recognized);
        // A category the taxonomy lacks gives none.
        let off = vec!["en:not-a-category".to_string()];
        assert!(!item_ingredient(taxonomy(), "Mon p'tit plaisir", None, &off).recognized);
    }

    #[test]
    fn a_link_is_shown_with_its_label_and_author() {
        let t = taxonomy();
        let label = t.label(t.tag("en:fermented-creams").unwrap()).to_string();
        assert_eq!(
            item_ingredient(
                t,
                "Mon p'tit plaisir",
                Some(("en:fermented-creams", uid())),
                &[]
            ),
            ItemIngredient {
                recognized: true,
                link: Some(ItemLink {
                    tag: "en:fermented-creams".to_string(),
                    label,
                    created_by: uid(),
                }),
                non_food: LinkChoice::non_food(),
            }
        );
    }

    #[test]
    fn a_link_to_a_lost_category_is_no_link() {
        assert_eq!(
            item_ingredient(
                taxonomy(),
                "Mon p'tit plaisir",
                Some(("en:not-a-category", uid())),
                &[]
            ),
            ItemIngredient {
                recognized: false,
                link: None,
                non_food: LinkChoice::non_food(),
            }
        );
        // The name's own category still counts.
        let lait = item_ingredient(taxonomy(), "Lait", Some(("en:not-a-category", uid())), &[]);
        assert!(lait.recognized && lait.link.is_none(), "{lait:?}");
    }

    fn checked(name: &str, tag: &str) -> Result<(String, String, String), &'static str> {
        let t = taxonomy();
        validate_link(t, name, tag).map(|(n, k, tag)| (n.to_string(), k, tag.id(t).to_string()))
    }

    // -- non-food (#1134) -------------------------------------------------

    #[test]
    fn non_food_is_a_valid_link_outside_the_taxonomy() {
        assert_eq!(NON_FOOD, "non-food");
        // Never one of the taxonomy's ids, so never mistaken for a category.
        assert!(taxonomy().tag(NON_FOOD).is_none());
        assert_eq!(
            checked(" Lessive ", "non-food"),
            Ok((
                "Lessive".to_string(),
                "lessive".to_string(),
                "non-food".to_string()
            ))
        );
    }

    #[test]
    fn non_food_is_taken_as_written_only() {
        for tag in [
            "Non-Food",
            "NON-FOOD",
            "non_food",
            " non-food",
            "non-food ",
            "en:non-food",
            "Non alimentaire",
        ] {
            assert_eq!(checked("Lessive", tag), Err("unknown_tag"), "{tag:?}");
        }
    }

    #[test]
    fn a_non_food_link_reads_back_with_its_label() {
        let link = IngredientLink::from(LinkRow {
            name: "Lessive".to_string(),
            tag: NON_FOOD.to_string(),
            created_by: uid(),
            updated_at: Utc::now(),
        });
        assert_eq!(link.tag, "non-food");
        assert_eq!(link.label, "Non alimentaire");
    }

    #[test]
    fn a_non_food_article_is_settled_and_counts_as_no_ingredient() {
        // Even a name, or a scanned category, the taxonomy reads as food:
        // the link says otherwise (« Vinaigre blanc » for the cleaning).
        let off = ["en:vinegars".to_string()];
        for (name, off) in [("Lessive", &[][..]), ("Vinaigre blanc", &off[..])] {
            assert_eq!(
                item_ingredient(taxonomy(), name, Some((NON_FOOD, uid())), off),
                ItemIngredient {
                    recognized: true,
                    link: Some(ItemLink {
                        tag: "non-food".to_string(),
                        label: "Non alimentaire".to_string(),
                        created_by: uid(),
                    }),
                    non_food: LinkChoice::non_food(),
                },
                "{name}"
            );
        }
    }

    #[test]
    fn every_article_page_offers_non_food() {
        let page = item_ingredient(taxonomy(), "Mon p'tit plaisir", None, &[]);
        assert_eq!(
            page.non_food,
            LinkChoice {
                tag: "non-food".to_string(),
                label: "Non alimentaire".to_string()
            }
        );
    }

    // -- the type read from a name (#1138) --------------------------------

    fn guessed(tag: &str, guess: TypeGuess) -> ScannedType {
        let t = taxonomy();
        ScannedType {
            tag: tag.to_string(),
            label: t
                .tag(tag)
                .map_or(NON_FOOD_LABEL, |id| t.label(id))
                .to_string(),
            from_link: false,
            guess: Some(guess),
        }
    }

    #[test]
    fn a_name_proposes_its_category_its_suggestion_or_non_food() {
        let t = taxonomy();
        assert_eq!(
            name_type(t, "Lait demi-écrémé Lactel"),
            guessed("en:semi-skimmed-milks", TypeGuess::Name)
        );
        assert_eq!(
            name_type(t, "Car olives vertes"),
            guessed("en:green-olives", TypeGuess::Suggestion)
        );
        // Below the minimum of words, « Non alimentaire » by default.
        for name in ["Lessive", "Pyros nrj pomme", "", "Papier toilette"] {
            assert_eq!(
                name_type(t, name),
                guessed(NON_FOOD, TypeGuess::NonFood),
                "{name:?}"
            );
        }
    }

    #[test]
    fn a_recognition_proposes_its_category_as_sure_as_asked() {
        let t = taxonomy();
        let milks = t.tag("en:milks");
        let sure = |guess| guessed_type(t, milks, Confidence::Exact, guess);
        assert_eq!(sure(None).guess, None);
        assert_eq!(sure(Some(TypeGuess::Name)).guess, Some(TypeGuess::Name));
        // A suggestion is always one.
        assert_eq!(
            guessed_type(t, milks, Confidence::Suggestion, None),
            guessed("en:milks", TypeGuess::Suggestion)
        );
        assert_eq!(
            guessed_type(t, None, Confidence::None, None),
            guessed(NON_FOOD, TypeGuess::NonFood)
        );
        // A category named in no French gives no type to show.
        assert_eq!(
            guessed_type(t, t.tag("en:ales"), Confidence::Exact, None),
            guessed(NON_FOOD, TypeGuess::NonFood)
        );
    }

    #[test]
    fn a_link_to_a_known_category_is_valid() {
        assert_eq!(
            checked("  Mon p'tit plaisir ", "en:fermented-creams"),
            Ok((
                "Mon p'tit plaisir".to_string(),
                "mon p tit plaisir".to_string(),
                "en:fermented-creams".to_string()
            ))
        );
    }

    #[test]
    fn a_category_the_taxonomy_lacks_is_refused() {
        assert_eq!(
            checked("Mon p'tit plaisir", "en:not-a-category"),
            Err("unknown_tag")
        );
        assert_eq!(checked("Mon p'tit plaisir", ""), Err("unknown_tag"));
        // The id as written: no case folding.
        assert_eq!(
            checked("Mon p'tit plaisir", "EN:FERMENTED-CREAMS"),
            Err("unknown_tag")
        );
    }

    #[test]
    fn a_name_without_a_word_or_too_long_is_refused() {
        assert_eq!(checked("   ", "en:fermented-creams"), Err("name_required"));
        assert_eq!(checked("de", "en:fermented-creams"), Err("name_required"));
        let long = "é".repeat(LINK_NAME_MAX);
        assert!(checked(&long, "en:fermented-creams").is_ok());
        let longer = "é".repeat(LINK_NAME_MAX + 1);
        assert_eq!(
            checked(&longer, "en:fermented-creams"),
            Err("name_too_long")
        );
    }
}
