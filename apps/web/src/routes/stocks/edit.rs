//! `/stocks/:id/edit` — full edit of a stock item (name/category/quantity/
//! unit/threshold/expiry date). Same permission bar as delete (`can_modify`): a
//! non-permitted user never sees the form (GET → forbidden page), and the
//! backend 403 is mapped to `?error=forbidden` on the detail page defensively.
//! `?expires_on=YYYY-MM-DD` pre-fills the date with the one a GS1 code
//! carried (#403, "Déjà en stock"): shown, marked as read on the code, and
//! saved only if the member submits the form.
//! An article without a date opens with "Pas de date de péremption"
//! checked (#804); checked, the date is cleared whatever the field holds.
//! A blank category, threshold or expiry date *clears* it (sent as `Some(None)` per the
//! backend's double-`Option` PATCH contract). Success (200) → PRG
//! `/stocks/:id?notice=item_updated`.
//!
//! « Type d'article » (#1135, `item_type`) opens with the link the
//! article's name has. Saved, a new type is put as the link of the
//! (new) name; an emptied field removes the link of an unchanged name
//! (`item_type::link_op`). A link refused once the article is saved lands
//! on its page with the reason (`?error=`).

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::Form;
use chrono::NaiveDate;
use manage_our_home_shared::dto::stocks::{StockItemResponse, UpdateStockItemRequest};
use manage_our_home_shared::validation::stocks::{normalize_unit, validate_item_form};
use uuid::Uuid;

use crate::app::{html_escape, shell_with_header, Width};
use crate::assets::Script;
use crate::layout::CurrentUser;
use crate::routes::account::allergies::Found;
use crate::state::{api_request_auth, AppState};

use super::detail::fetch_ingredient;
use super::item_type::{
    apply as apply_link, family_types, link_op, linked_field, read as read_type, type_field,
    TypeField,
};

use super::new::{
    chosen_expires_on, error_message, form_error_code, form_fields, parse_expires_on,
    parse_quantity, parse_threshold, DateOrigin, ItemForm,
};
use super::{
    can_modify, family_context, forbidden_page, item_not_found_page, service_unavailable_page,
    stocks_cookie,
};

fn page(
    header: &str,
    id: Uuid,
    name: &str,
    form: &ItemForm,
    item_type: &TypeField,
    error: Option<&str>,
) -> String {
    let error_html = error
        .map(|e| format!(r#"<p class="notice error">{}</p>"#, html_escape(e)))
        .unwrap_or_default();
    let fields = form_fields(
        &form.name,
        &type_field(item_type),
        &form.category,
        &form.quantity,
        &form.unit,
        &form.reorder_threshold,
        &form.expires_on,
        &form.expires_on_origin,
        form.no_expiry.is_some(),
    );
    let body = format!(
        r#"<h1>Modifier — {name_esc}</h1>
{error_html}
<form method="post" action="/stocks/{id}/edit">
{fields}
<button type="submit">Enregistrer</button>
</form>
{picker}
<div class="links"><a href="/stocks/{id}">Retour au détail</a></div>"#,
        name_esc = html_escape(name),
        picker = Script::TypePicker.tag(),
    );
    shell_with_header(Width::Form, "Modifier l'article", header, &body)
}

/// Fetches an item, returning it or an early boxed `Response` (404/unavailable).
async fn fetch_item(
    state: &AppState,
    gid: Uuid,
    item_id: Uuid,
    cookie: Option<&str>,
) -> Result<StockItemResponse, Box<Response>> {
    match api_request_auth(
        state,
        reqwest::Method::GET,
        &format!("/groups/{gid}/stock-items/{item_id}"),
        cookie,
        None,
    )
    .await
    {
        Ok(resp) if resp.status == reqwest::StatusCode::OK => {
            serde_json::from_value::<StockItemResponse>(resp.body)
                .map_err(|_| Box::new(service_unavailable_page().into_response()))
        }
        Ok(resp) if resp.status == reqwest::StatusCode::NOT_FOUND => {
            Err(Box::new(item_not_found_page().into_response()))
        }
        _ => Err(Box::new(service_unavailable_page().into_response())),
    }
}

/// The edit form of `item`, with the date a scan proposes (`proposed`) in
/// place of its own. The type field is apart (`item_type::linked_field`).
fn edit_form(item: &StockItemResponse, proposed: Option<NaiveDate>) -> ItemForm {
    ItemForm {
        name: item.name.clone(),
        category: item.category.clone().unwrap_or_default(),
        quantity: super::fmt_num(item.quantity),
        unit: item.unit.clone(),
        reorder_threshold: item
            .reorder_threshold
            .map(super::fmt_num)
            .unwrap_or_default(),
        expires_on: proposed
            .or(item.expires_on)
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_default(),
        // The edit form neither shows nor sends the code (#402): a PATCH
        // leaves it as it is.
        barcode: String::new(),
        expires_on_origin: if proposed.is_some() {
            DateOrigin::Code
        } else {
            DateOrigin::Member
        },
        // An article without a date opens with "Pas de date de péremption"
        // checked (#804), unless a scan proposes one.
        no_expiry: (proposed.is_none() && item.expires_on.is_none()).then(|| "1".to_string()),
        item_type: String::new(),
        item_type_tag: String::new(),
    }
}

/// The type field of a form sent back: what it held, the family's types
/// as its suggestions.
fn typed(form: &ItemForm, types: Vec<Found>) -> TypeField {
    TypeField {
        label: form.item_type.clone(),
        tag: form.item_type_tag.clone(),
        suggestions: types,
        ..TypeField::default()
    }
}

#[derive(serde::Deserialize, Default)]
pub struct EditQuery {
    /// The date a GS1 code carried, proposed from "Déjà en stock" (#403).
    #[serde(default)]
    expires_on: Option<String>,
}

pub async fn get(
    CurrentUser(me): CurrentUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(item_id): Path<Uuid>,
    Query(query): Query<EditQuery>,
) -> Response {
    let Some(fam) = family_context(&state, &headers, &me, &format!("/stocks/{item_id}/edit")).await
    else {
        return Redirect::to("/groups/new").into_response();
    };
    let cookie = stocks_cookie(&headers);
    let item = match fetch_item(&state, fam.gid, item_id, cookie.as_deref()).await {
        Ok(item) => item,
        Err(resp) => return *resp,
    };

    if !can_modify(&fam.role, &fam.edit_min_role, item.created_by == me.user_id) {
        return forbidden_page().into_response();
    }

    // A date proposed by the scan replaces the article's in the field; an
    // unreadable one is ignored.
    let proposed = query
        .expires_on
        .as_deref()
        .and_then(|d| parse_expires_on(d).ok().flatten());
    let mut form = edit_form(&item, proposed);
    let ingredient = fetch_ingredient(&state, fam.gid, item_id, cookie.as_deref()).await;
    let item_type = TypeField {
        suggestions: family_types(&state, fam.gid, cookie.as_deref()).await,
        ..linked_field(ingredient.as_ref())
    };
    form.item_type = item_type.label.clone();
    form.item_type_tag = item_type.tag.clone();
    Html(page(
        &fam.header,
        item_id,
        &item.name,
        &form,
        &item_type,
        None,
    ))
    .into_response()
}

pub async fn post(
    CurrentUser(me): CurrentUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(item_id): Path<Uuid>,
    Form(form): Form<ItemForm>,
) -> Response {
    let Some(fam) = family_context(&state, &headers, &me, &format!("/stocks/{item_id}/edit")).await
    else {
        return Redirect::to("/groups/new").into_response();
    };

    let cookie = stocks_cookie(&headers);
    let types = family_types(&state, fam.gid, cookie.as_deref()).await;
    let render_error = |code: &str| {
        Html(page(
            &fam.header,
            item_id,
            &form.name,
            &form,
            &typed(&form, types.clone()),
            Some(error_message(code)),
        ))
        .into_response()
    };

    let Some(quantity) = parse_quantity(&form.quantity) else {
        return render_error("quantity_must_be_non_negative");
    };
    let Ok(reorder_threshold) = parse_threshold(&form.reorder_threshold) else {
        return render_error("reorder_threshold_must_be_non_negative");
    };
    let Ok(expires_on) = chosen_expires_on(form.no_expiry.is_some(), &form.expires_on) else {
        return render_error("invalid_expires_on");
    };
    if let Err(e) = validate_item_form(&form.name, quantity, reorder_threshold) {
        return render_error(form_error_code(e));
    }
    // The type is checked before anything is written (#1135).
    let item_tag = match read_type(
        &state,
        cookie.as_deref(),
        &form.item_type,
        &form.item_type_tag,
    )
    .await
    {
        Ok(tag) => tag,
        Err((error, found)) => {
            let mut suggestions = found;
            suggestions.extend(types.iter().cloned());
            // The id sent with a name no type bears is no longer its own.
            let item_type = TypeField {
                error: Some(error),
                tag: String::new(),
                ..typed(&form, suggestions)
            };
            return Html(page(
                &fam.header,
                item_id,
                &form.name,
                &form,
                &item_type,
                None,
            ))
            .into_response();
        }
    };
    // The name and its link as they were, before the PATCH renames it.
    let before = match fetch_item(&state, fam.gid, item_id, cookie.as_deref()).await {
        Ok(item) => item,
        Err(resp) => return *resp,
    };
    let was = fetch_ingredient(&state, fam.gid, item_id, cookie.as_deref())
        .await
        .and_then(|i| i.link)
        .map(|l| l.tag);

    // A blank category clears it (`Some(None)`); the edit form always sends
    // every field, so each is `Some(...)` (never "leave untouched").
    let category = {
        let c = form.category.trim();
        Some((!c.is_empty()).then(|| c.to_string()))
    };
    let body = UpdateStockItemRequest {
        name: Some(form.name.trim().to_string()),
        category,
        quantity: Some(quantity),
        unit: Some(normalize_unit(&form.unit)),
        reorder_threshold: Some(reorder_threshold),
        expires_on: Some(expires_on),
    };

    let result = api_request_auth(
        &state,
        reqwest::Method::PATCH,
        &format!("/groups/{}/stock-items/{}", fam.gid, item_id),
        cookie.as_deref(),
        Some(serde_json::to_value(&body).unwrap()),
    )
    .await;

    match result {
        Ok(resp) if resp.status == reqwest::StatusCode::OK => {
            let name = form.name.trim();
            let op = link_op(item_tag.as_deref(), was.as_deref(), name != before.name);
            match apply_link(&state, fam.gid, cookie.as_deref(), name, &op).await {
                Ok(()) => {
                    Redirect::to(&format!("/stocks/{item_id}?notice=item_updated")).into_response()
                }
                Err(code) => {
                    Redirect::to(&format!("/stocks/{item_id}?error={code}")).into_response()
                }
            }
        }
        Ok(resp) if resp.status == reqwest::StatusCode::FORBIDDEN => {
            Redirect::to(&format!("/stocks/{item_id}?error=forbidden")).into_response()
        }
        Ok(resp) if resp.status == reqwest::StatusCode::NOT_FOUND => {
            item_not_found_page().into_response()
        }
        Ok(resp) if resp.status == reqwest::StatusCode::BAD_REQUEST => {
            let code = resp
                .body
                .get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("unavailable");
            render_error(code)
        }
        Ok(_) | Err(_) => render_error("unavailable"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(expires_on: Option<NaiveDate>) -> StockItemResponse {
        serde_json::from_value(serde_json::json!({
            "id": Uuid::from_u128(5),
            "group_id": Uuid::nil(),
            "name": "Sel fin",
            "category": "Placard",
            "quantity": 1.0,
            "unit": "kg",
            "reorder_threshold": null,
            "low_stock": false,
            "created_by": Uuid::from_u128(7),
            "created_at": "2026-10-01T10:00:00Z",
            "updated_at": "2026-10-01T10:00:00Z",
            "expires_on": expires_on,
            "expiry_status": "unknown",
        }))
        .unwrap()
    }

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn an_article_without_a_date_opens_with_the_box_checked() {
        let form = edit_form(&item(None), None);
        assert!(form.no_expiry.is_some());
        assert_eq!(form.expires_on, "");
    }

    #[test]
    fn an_article_with_a_date_or_a_proposed_one_opens_unchecked() {
        let dated = edit_form(&item(Some(day(2027, 3, 1))), None);
        assert!(dated.no_expiry.is_none());
        assert_eq!(dated.expires_on, "2027-03-01");
        // A date read on a code (#403) is proposed for the member to save.
        let proposed = edit_form(&item(None), Some(day(2027, 1, 31)));
        assert!(proposed.no_expiry.is_none());
        assert_eq!(proposed.expires_on, "2027-01-31");
        assert_eq!(proposed.expires_on_origin, DateOrigin::Code);
    }
}
