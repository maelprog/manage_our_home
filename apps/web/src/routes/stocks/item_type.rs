//! The article's type (#1135, maquette validée le 2026-12-12): a field of
//! its own, beside the name, on `/stocks/new` (the scan included) and
//! `/stocks/:id/edit`. One choice among the taxonomy's categories
//! (`POST /taxonomy/search`) and « Non alimentaire » (`non-food`, #1134);
//! what it holds is written as the family's link for the article's name
//! (#903, `PUT …/ingredient-links/{name}`) along with the article. Empty,
//! no link is written.
//!
//! Without JavaScript the field is text with a `<datalist>` the server
//! fills: « Non alimentaire », the value held, the types the family
//! already linked, and, after a value no type bears, what a search for it
//! found. `TYPE_PICKER_SCRIPT` makes it a combobox that searches as one
//! types (`POST /stocks/types`), puts the chosen type's id in the hidden
//! `item_type_tag`, and drops the datalist.
//!
//! The server reads the text (`choose`): « Non alimentaire », or the type
//! of that name — the hidden id only tells two types of one name apart, or
//! stands for a name too long to search. A name no type bears comes back
//! with the field in error, the form unsaved.

use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::{Form, Json};
use manage_our_home_shared::dto::stocks::{ScanResult, ScannedType, TypeGuess, TypeProposal};
use manage_our_home_shared::validation::dietary::search_query_fits;
use uuid::Uuid;

use crate::app::html_escape;
use crate::icons::{icon, Icon};
use crate::layout::CurrentUser;
use crate::routes::account::allergies::Found;
use crate::state::{api_request_auth, AppState};

use super::detail::{link_path, ItemIngredient};
use super::stocks_cookie;

/// The link that says an article is no food (apps/api's
/// `ingredient_links::NON_FOOD`, #1134), and its label.
pub(crate) const NON_FOOD: &str = "non-food";
pub(crate) const NON_FOOD_LABEL: &str = "Non alimentaire";

/// The type picker's behaviour (`assets::Script::TypePicker`), loaded right
/// after the form that holds the field.
pub(crate) const TYPE_PICKER_SCRIPT: &str = include_str!("../../type-picker.js");

/// Past this many characters the chosen name is written out in full under
/// the field, which cuts it.
const LONG_LABEL: usize = 40;

/// Why the field is in error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TypeError {
    /// No type bears the name typed.
    Unknown,
    /// The search that checks it did not answer.
    Unavailable,
}

/// What the field shows.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct TypeField {
    /// The text in the field.
    pub(crate) label: String,
    /// The id of the type it stands for, when known.
    pub(crate) tag: String,
    /// Where a proposed value comes from, or that none was found (scan).
    pub(crate) note: Option<String>,
    pub(crate) error: Option<TypeError>,
    /// The datalist's values after « Non alimentaire ».
    pub(crate) suggestions: Vec<Found>,
    /// Set where the field proposes a type as the article's name is typed
    /// (#1138): the script asks `POST /stocks/types/proposal`.
    pub(crate) propose: Option<Propose>,
}

/// Where a field proposes its type from (#1138): the family to ask for,
/// and the `name` of the form's field holding the article's name.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Propose {
    pub(crate) group: Uuid,
    pub(crate) from: &'static str,
}

/// The note under a type read from `what` (« le nom », « le libellé du
/// ticket ») alone (#1138): always one to confirm.
pub(crate) fn guess_note(guess: TypeGuess, what: &str) -> String {
    match guess {
        TypeGuess::Name => {
            format!("Reconnu d'après {what} : vérifiez-le, vous pouvez le modifier.")
        }
        TypeGuess::Suggestion => format!(
            "Suggéré d'après une partie {} : à confirmer, vous pouvez le modifier.",
            of(what)
        ),
        TypeGuess::NonFood => format!(
            "Aucun type reconnu d'après {what} : « {NON_FOOD_LABEL} » par défaut. Changez-le s'il s'agit d'un aliment."
        ),
    }
}

/// « de » before `what`, contracted: « du nom », « du libellé ».
fn of(what: &str) -> String {
    match what.strip_prefix("le ") {
        Some(rest) => format!("du {rest}"),
        None => format!("de {what}"),
    }
}

/// The note of the family's link for the name.
const LINK_NOTE: &str = "Le type que la famille a déjà donné à ce nom : vous pouvez le modifier.";

/// `POST /stocks/types/proposal`'s answer for the type apps/api proposes:
/// its id, its label and the note to show; `{}` for none.
pub(crate) fn proposal_json(proposed: Option<&ScannedType>) -> serde_json::Value {
    let Some(t) = proposed else {
        return serde_json::json!({});
    };
    let note = match (t.from_link, t.guess) {
        (true, _) => LINK_NOTE.to_string(),
        (false, Some(guess)) => guess_note(guess, "le nom"),
        (false, None) => guess_note(TypeGuess::Name, "le nom"),
    };
    serde_json::json!({ "tag": t.tag, "label": t.label, "note": note })
}

/// The field, its hidden id, its datalist, and the hooks
/// `TYPE_PICKER_SCRIPT` reads: the ▾ and ✕ buttons and the list, hidden
/// until the script shows them, the polite live region it speaks in, and
/// the check mark it copies onto the chosen option.
pub(crate) fn type_field(f: &TypeField) -> String {
    render(f, "", "", "")
}

/// The field as one of several on a page (#1136): its ids and field names
/// numbered `at` (`item-type-3`, `item_type.3`), and `unavailable`, what
/// the script says to do when the search does not answer.
pub(crate) fn type_field_in(f: &TypeField, at: &str, unavailable: &str) -> String {
    render(
        f,
        &format!("-{at}"),
        &format!(".{at}"),
        &format!(r#" data-unavailable="{}""#, html_escape(unavailable)),
    )
}

/// The field, its ids ending in `id`, its names in `name`; `attrs` on its
/// block.
fn render(f: &TypeField, id: &str, name: &str, attrs: &str) -> String {
    let hint_id = format!("item-type-hint{id}");
    let err_id = format!("item-type-err{id}");
    let note_id = format!("item-type-note{id}");
    let mut described = vec![hint_id.as_str()];
    let error = f.error.map(|e| match e {
        TypeError::Unknown => {
            "Ce type n'existe pas. Choisissez-en un dans la liste, ou videz le champ."
        }
        TypeError::Unavailable => {
            "Impossible de vérifier ce type pour le moment. Réessayez, ou videz le champ."
        }
    });
    let error_html = match error {
        Some(text) => {
            described.push(&err_id);
            // A span, as the note: a `<p>` would bring its default margins.
            format!("\n<span class=\"field-error\" id=\"{err_id}\">{text}</span>")
        }
        None => String::new(),
    };
    let note_html = match &f.note {
        Some(note) => {
            described.push(&note_id);
            format!(
                "\n<span class=\"muted\" id=\"{note_id}\" data-type-note>{}</span>",
                html_escape(note)
            )
        }
        None => String::new(),
    };
    let full = if f.error.is_none() && f.label.chars().count() > LONG_LABEL {
        format!(
            "\n<span data-type-full><span class=\"muted\">Type choisi :</span> {}</span>",
            html_escape(&f.label)
        )
    } else {
        String::new()
    };
    let mut seen = vec![NON_FOOD_LABEL.to_lowercase()];
    let mut options = format!(r#"<option value="{NON_FOOD_LABEL}"></option>"#);
    for s in &f.suggestions {
        let key = s.label.trim().to_lowercase();
        if key.is_empty() || seen.contains(&key) {
            continue;
        }
        seen.push(key);
        options.push_str(&format!(
            r#"<option value="{}"></option>"#,
            html_escape(&s.label)
        ));
    }
    let state = match (f.error, f.tag.is_empty()) {
        (Some(_), _) => r#" aria-invalid="true""#,
        (None, false) => r#" class="picked""#,
        (None, true) => "",
    };
    let propose = match &f.propose {
        Some(p) => format!(
            r#" data-propose="/stocks/types/proposal" data-propose-group="{}" data-propose-from="{}""#,
            p.group,
            html_escape(p.from)
        ),
        None => String::new(),
    };
    format!(
        r#"<div class="field" data-type-picker data-search="/stocks/types"{propose}{attrs}>
<label for="item-type{id}">Type d'article</label>
<div class="tbox"><input type="text" id="item-type{id}" name="item_type{name}" value="{value}" placeholder="Rechercher un type (ex. pâtes, lait)" list="types{id}" autocomplete="off" aria-describedby="{described}"{state}/><button type="button" class="end" data-type-toggle aria-label="Voir les types" aria-expanded="false" aria-controls="types-list{id}" tabindex="-1" hidden>{expand}</button><button type="button" class="end" data-type-clear aria-label="Effacer le type d'article" hidden>{close}</button><ul class="combo-list" id="types-list{id}" role="listbox" aria-label="Types d'article" hidden></ul></div>
<input type="hidden" name="item_type_tag{name}" value="{tag}"/>
<datalist id="types{id}">{options}</datalist>{full}{error_html}{note_html}
<span class="muted" id="{hint_id}">Optionnel. Relie l'article à un type d'aliment, pour les recettes et les courses.<span data-hidden-with-js> Choisissez dans les suggestions du navigateur.</span></span>
<p class="sr-only" id="item-type-live{id}" aria-live="polite"></p>
<template data-type-tick>{check}</template>
</div>"#,
        value = html_escape(&f.label),
        described = described.join(" "),
        tag = html_escape(&f.tag),
        expand = icon(Icon::Expand),
        close = icon(Icon::Close),
        check = icon(Icon::Check),
    )
}

/// What the field holds once read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Choice {
    /// Empty: no link written.
    Nothing,
    /// The id to link the article's name to.
    Tag(String),
    /// A name no type bears.
    Unknown,
}

/// Whether reading `label` takes a search: neither empty nor « Non
/// alimentaire », and short enough for `POST /taxonomy/search`.
pub(crate) fn needs_search(label: &str) -> bool {
    let label = label.trim();
    !label.is_empty() && !is_non_food(label) && search_query_fits(label)
}

/// Whether `name` holds a word as apps/api keys a link by it
/// (`ingredient_links::link_key`, `taxonomy::normalize`): a run of letters
/// or digits other than `d`, `de`, `du`, `des`, once the leading `l`, `le`,
/// `la`, `les` are dropped. A name without one takes no type: apps/api
/// refuses its link (`name_required`, #1156).
pub(crate) fn holds_a_word(name: &str) -> bool {
    let lower = name.to_lowercase();
    let mut words = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !matches!(*w, "d" | "de" | "du" | "des"))
        .skip_while(|w| matches!(*w, "l" | "le" | "la" | "les"));
    words.next().is_some()
}

fn is_non_food(label: &str) -> bool {
    label.trim().to_lowercase() == NON_FOOD_LABEL.to_lowercase()
}

/// What the field holds: `label`, the text sent; `hint`, the hidden id the
/// script put there with it; `found`, what a search for `label` answered,
/// `None` when none ran (`needs_search`). The type bearing that very name,
/// case aside — `hint` if it is one of them — else, for a name too long to
/// search, `hint`; else no type.
pub(crate) fn choose(label: &str, hint: &str, found: Option<&[Found]>) -> Choice {
    let label = label.trim();
    let hint = hint.trim();
    if label.is_empty() {
        return Choice::Nothing;
    }
    if is_non_food(label) {
        return Choice::Tag(NON_FOOD.to_string());
    }
    match found {
        Some(found) => {
            let wanted = label.to_lowercase();
            let mut same = found
                .iter()
                .filter(|f| f.label.trim().to_lowercase() == wanted);
            let first = same.clone().next();
            match same.find(|f| !hint.is_empty() && f.tag == hint).or(first) {
                Some(f) => Choice::Tag(f.tag.clone()),
                None => Choice::Unknown,
            }
        }
        None if !hint.is_empty() => Choice::Tag(hint.to_string()),
        None => Choice::Unknown,
    }
}

/// What saving an edited article does to its name's link: `chosen`, the
/// type read; `was`, the link its name had before; `renamed`, whether the
/// name changed. A new type, or any type under a new name, is put; an
/// emptied field removes the link of the unchanged name — under a new
/// name, the old name's link stays for the other articles bearing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LinkOp {
    Keep,
    Put(String),
    Delete,
}

pub(crate) fn link_op(chosen: Option<&str>, was: Option<&str>, renamed: bool) -> LinkOp {
    match (chosen, was) {
        (Some(tag), was) if renamed || was != Some(tag) => LinkOp::Put(tag.to_string()),
        (None, Some(_)) if !renamed => LinkOp::Delete,
        _ => LinkOp::Keep,
    }
}

/// The field a scan pre-fills (#1135): the type apps/api proposes, with
/// where it comes from — the type read from the product's name, to be
/// confirmed, included (#1138) —, or, when the product's category has no
/// equivalent, an empty field that says so.
pub(crate) fn scanned_field(scan: &ScanResult) -> TypeField {
    match (&scan.item_type, &scan.unmatched_category) {
        (Some(t), unmatched) => TypeField {
            label: t.label.clone(),
            tag: t.tag.clone(),
            note: Some(match (t.from_link, t.guess, unmatched) {
                (true, _, _) => LINK_NOTE.to_string(),
                (false, Some(TypeGuess::NonFood), Some(category)) => format!(
                    "La catégorie « {category} » du produit n'a pas d'équivalent et son nom n'en donne aucun : « {NON_FOOD_LABEL} » par défaut. Changez-le s'il s'agit d'un aliment."
                ),
                (false, Some(guess), _) => guess_note(guess, "le nom"),
                (false, None, _) => {
                    "Reconnu d'après le code-barres : vérifiez-le, vous pouvez le modifier."
                        .to_string()
                }
            }),
            ..TypeField::default()
        },
        (None, Some(category)) => TypeField {
            note: Some(format!(
                "La catégorie « {category} » du produit n'a pas d'équivalent : choisissez un type, ou laissez vide."
            )),
            ..TypeField::default()
        },
        (None, None) => TypeField::default(),
    }
}

/// The field an edit opens with: the link the article's name has.
pub(crate) fn linked_field(ingredient: Option<&ItemIngredient>) -> TypeField {
    match ingredient.and_then(|i| i.link.as_ref()) {
        Some(link) => TypeField {
            label: link.label.clone(),
            tag: link.tag.clone(),
            ..TypeField::default()
        },
        None => TypeField::default(),
    }
}

/// The code `/stocks/:id` shows (its `error_text`) for a link not written
/// along with the article.
pub(crate) fn link_error(status: reqwest::StatusCode, body: &serde_json::Value) -> &'static str {
    let code = body.get("error").and_then(|e| e.as_str());
    match status {
        reqwest::StatusCode::BAD_REQUEST if code == Some("unknown_tag") => "unknown_ingredient",
        reqwest::StatusCode::CONFLICT => "link_limit",
        reqwest::StatusCode::FORBIDDEN => "forbidden",
        _ => "link_unavailable",
    }
}

/// `POST /taxonomy/search` for `query`; `None` when it does not answer.
pub(crate) async fn search(
    state: &AppState,
    cookie: Option<&str>,
    query: &str,
) -> Option<Vec<Found>> {
    #[derive(serde::Deserialize)]
    struct Results {
        results: Vec<Found>,
    }
    let resp = api_request_auth(
        state,
        reqwest::Method::POST,
        "/taxonomy/search",
        cookie,
        Some(serde_json::json!({ "query": query })),
    )
    .await
    .ok()?;
    if resp.status != reqwest::StatusCode::OK {
        return None;
    }
    serde_json::from_value::<Results>(resp.body)
        .ok()
        .map(|r| r.results)
}

/// Reads the field (`choose`), searching when it takes one. `Err` puts
/// the field in error.
pub(crate) async fn read(
    state: &AppState,
    cookie: Option<&str>,
    label: &str,
    hint: &str,
) -> Result<Option<String>, (TypeError, Vec<Found>)> {
    let found = if needs_search(label) {
        match search(state, cookie, label.trim()).await {
            Some(found) => Some(found),
            None => return Err((TypeError::Unavailable, Vec::new())),
        }
    } else {
        None
    };
    match choose(label, hint, found.as_deref()) {
        Choice::Nothing => Ok(None),
        Choice::Tag(tag) => Ok(Some(tag)),
        // What the search found is offered in the datalist.
        Choice::Unknown => Err((TypeError::Unknown, found.unwrap_or_default())),
    }
}

/// What the searches of a page's fields answered (#1156), by
/// [`search_key`]; `None` for a search that did not answer.
pub(crate) type Answers = std::collections::HashMap<String, Option<Vec<Found>>>;

/// The key of a text in [`Answers`]: one search per text, case and the
/// spaces around it aside.
pub(crate) fn search_key(label: &str) -> String {
    label.trim().to_lowercase()
}

/// [`read`], from the [`Answers`] of the searches already run: a text
/// that takes a search and has no answer reads as one that did not answer.
pub(crate) fn read_with(
    label: &str,
    hint: &str,
    answers: &Answers,
) -> Result<Option<String>, (TypeError, Vec<Found>)> {
    let found = if needs_search(label) {
        match answers.get(&search_key(label)) {
            Some(Some(found)) => Some(found.as_slice()),
            _ => return Err((TypeError::Unavailable, Vec::new())),
        }
    } else {
        None
    };
    match choose(label, hint, found) {
        Choice::Nothing => Ok(None),
        Choice::Tag(tag) => Ok(Some(tag)),
        Choice::Unknown => Err((TypeError::Unknown, found.unwrap_or_default().to_vec())),
    }
}

/// The types the family already linked a name to, by name, for the
/// datalist; none when the API does not answer.
pub(crate) async fn family_types(state: &AppState, gid: Uuid, cookie: Option<&str>) -> Vec<Found> {
    #[derive(serde::Deserialize)]
    struct Links {
        links: Vec<Found>,
    }
    let Ok(resp) = api_request_auth(
        state,
        reqwest::Method::GET,
        &format!("/groups/{gid}/ingredient-links"),
        cookie,
        None,
    )
    .await
    else {
        return Vec::new();
    };
    if resp.status != reqwest::StatusCode::OK {
        return Vec::new();
    }
    let mut types: Vec<Found> = serde_json::from_value::<Links>(resp.body)
        .map(|l| l.links)
        .unwrap_or_default()
        .into_iter()
        .filter(|l| l.tag != NON_FOOD && !l.label.is_empty())
        .collect();
    types.sort_by(|a, b| a.label.cmp(&b.label));
    types.dedup_by(|a, b| a.tag == b.tag);
    types
}

/// Writes `op` for the article named `name`; `Err` carries the code of
/// `/stocks/:id`'s error. A link already gone counts as removed.
pub(crate) async fn apply(
    state: &AppState,
    gid: Uuid,
    cookie: Option<&str>,
    name: &str,
    op: &LinkOp,
) -> Result<(), &'static str> {
    let (method, body) = match op {
        LinkOp::Keep => return Ok(()),
        LinkOp::Put(tag) => (
            reqwest::Method::PUT,
            Some(serde_json::json!({ "tag": tag })),
        ),
        LinkOp::Delete => (reqwest::Method::DELETE, None),
    };
    match api_request_auth(state, method, &link_path(gid, name), cookie, body).await {
        Ok(resp) if resp.status.is_success() => Ok(()),
        Ok(resp) if matches!(op, LinkOp::Delete) => match resp.status {
            reqwest::StatusCode::NOT_FOUND => Ok(()),
            reqwest::StatusCode::FORBIDDEN => Err("forbidden"),
            _ => Err("unlink_unavailable"),
        },
        Ok(resp) => Err(link_error(resp.status, &resp.body)),
        Err(_) if matches!(op, LinkOp::Delete) => Err("unlink_unavailable"),
        Err(_) => Err("link_unavailable"),
    }
}

#[derive(serde::Deserialize)]
pub struct TypeSearch {
    #[serde(default)]
    q: String,
}

/// `POST /stocks/types` — what `TYPE_PICKER_SCRIPT` offers as one types:
/// `POST /taxonomy/search`'s answer, `{"results": [{tag, label}]}`. A
/// `POST`, so that the term stays out of the address, as on the article's
/// page. 502 when the search does not answer.
pub async fn search_types(
    CurrentUser(_me): CurrentUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<TypeSearch>,
) -> Response {
    let query = form.q.trim();
    if query.is_empty() {
        return Json(serde_json::json!({ "results": [] })).into_response();
    }
    let cookie = stocks_cookie(&headers);
    match search(&state, cookie.as_deref(), query).await {
        Some(found) => {
            let results: Vec<_> = found
                .iter()
                .map(|f| serde_json::json!({ "tag": f.tag, "label": f.label }))
                .collect();
            Json(serde_json::json!({ "results": results })).into_response()
        }
        None => reqwest::StatusCode::BAD_GATEWAY.into_response(),
    }
}

#[derive(serde::Deserialize)]
pub struct TypeProposalForm {
    #[serde(default)]
    name: String,
    group: Uuid,
}

/// `POST /stocks/types/proposal` (#1138) — the type `TYPE_PICKER_SCRIPT`
/// proposes once the article's name is typed: apps/api's
/// `POST /groups/:id/type-proposal`, as [`proposal_json`] writes it, `{}`
/// for none. A `POST`, so that the name stays out of the address. 502
/// when apps/api does not answer; its refusal (not a member) as is.
pub async fn propose_type(
    CurrentUser(_me): CurrentUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<TypeProposalForm>,
) -> Response {
    let name = form.name.trim();
    if name.is_empty() {
        return Json(proposal_json(None)).into_response();
    }
    let cookie = stocks_cookie(&headers);
    let Ok(resp) = api_request_auth(
        &state,
        reqwest::Method::POST,
        &format!("/groups/{}/type-proposal", form.group),
        cookie.as_deref(),
        Some(serde_json::json!({ "name": name })),
    )
    .await
    else {
        return reqwest::StatusCode::BAD_GATEWAY.into_response();
    };
    if resp.status != reqwest::StatusCode::OK {
        return match resp.status {
            s if s.is_client_error() => s.into_response(),
            _ => reqwest::StatusCode::BAD_GATEWAY.into_response(),
        };
    }
    match serde_json::from_value::<TypeProposal>(resp.body) {
        Ok(p) => Json(proposal_json(p.item_type.as_ref())).into_response(),
        Err(_) => reqwest::StatusCode::BAD_GATEWAY.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use manage_our_home_shared::dto::stocks::{ScannedType, TypeGuess};

    fn found(pairs: &[(&str, &str)]) -> Vec<Found> {
        pairs
            .iter()
            .map(|(tag, label)| Found {
                tag: tag.to_string(),
                label: label.to_string(),
            })
            .collect()
    }

    #[test]
    fn an_empty_field_links_nothing_and_takes_no_search() {
        assert!(!needs_search("  "));
        assert_eq!(choose("  ", "en:pastas", None), Choice::Nothing);
    }

    #[test]
    fn non_food_is_read_whatever_its_case_without_a_search() {
        assert!(!needs_search(" non ALIMENTAIRE "));
        assert_eq!(
            choose(" non ALIMENTAIRE ", "", None),
            Choice::Tag("non-food".into())
        );
    }

    #[test]
    fn a_name_is_read_as_the_type_bearing_it() {
        assert!(needs_search("Pâtes alimentaires"));
        let results = found(&[
            ("en:pastas", "Pâtes alimentaires"),
            ("en:dry-pastas", "Pâtes alimentaires sèches"),
        ]);
        assert_eq!(
            choose("pâtes ALIMENTAIRES ", "", Some(&results)),
            Choice::Tag("en:pastas".into())
        );
        // A prefix is no name: the search found others, not this one.
        assert_eq!(choose("Pâtes ali", "", Some(&results)), Choice::Unknown);
        assert_eq!(choose("zzz", "", Some(&[])), Choice::Unknown);
    }

    #[test]
    fn the_hint_tells_two_types_of_one_name_apart_and_nothing_more() {
        let results = found(&[("en:a", "Pâté"), ("en:b", "Pâté")]);
        assert_eq!(
            choose("Pâté", "en:b", Some(&results)),
            Choice::Tag("en:b".into())
        );
        assert_eq!(
            choose("Pâté", "", Some(&results)),
            Choice::Tag("en:a".into())
        );
        // A hint left over from a value since typed over is not read.
        assert_eq!(
            choose("Lait", "en:pastas", Some(&found(&[("en:milks", "Lait")]))),
            Choice::Tag("en:milks".into())
        );
        assert_eq!(choose("Laitx", "en:pastas", Some(&[])), Choice::Unknown);
    }

    #[test]
    fn a_name_too_long_to_search_is_read_by_its_hint() {
        let long = "x".repeat(200);
        assert!(!needs_search(&long));
        assert_eq!(
            choose(&long, "en:long", None),
            Choice::Tag("en:long".into())
        );
        assert_eq!(choose(&long, "", None), Choice::Unknown);
    }

    #[test]
    fn an_edit_puts_a_new_type_and_removes_an_emptied_one() {
        assert_eq!(link_op(None, None, false), LinkOp::Keep);
        assert_eq!(link_op(Some("en:a"), Some("en:a"), false), LinkOp::Keep);
        assert_eq!(
            link_op(Some("en:b"), Some("en:a"), false),
            LinkOp::Put("en:b".into())
        );
        assert_eq!(
            link_op(Some("en:a"), None, false),
            LinkOp::Put("en:a".into())
        );
        assert_eq!(link_op(None, Some("en:a"), false), LinkOp::Delete);
    }

    #[test]
    fn under_a_new_name_the_type_is_put_and_the_old_link_stays() {
        assert_eq!(
            link_op(Some("en:a"), Some("en:a"), true),
            LinkOp::Put("en:a".into())
        );
        assert_eq!(link_op(None, Some("en:a"), true), LinkOp::Keep);
    }

    #[test]
    fn the_empty_field_is_named_described_and_offers_non_food() {
        let html = type_field(&TypeField::default());
        assert!(html.contains(r#"<label for="item-type">Type d'article</label>"#));
        assert!(html.contains(
            r#"<input type="text" id="item-type" name="item_type" value="" placeholder="Rechercher un type (ex. pâtes, lait)" list="types" autocomplete="off" aria-describedby="item-type-hint"/>"#
        ));
        assert!(html.contains(r#"<input type="hidden" name="item_type_tag" value=""/>"#));
        assert!(html.contains(
            r#"<datalist id="types"><option value="Non alimentaire"></option></datalist>"#
        ));
        assert!(html.contains(r#"<p class="sr-only" id="item-type-live" aria-live="polite"></p>"#));
        // The script's hooks, hidden until it runs.
        for hook in [
            r#"data-type-toggle aria-label="Voir les types" aria-expanded="false" aria-controls="types-list" tabindex="-1" hidden>"#,
            r#"data-type-clear aria-label="Effacer le type d'article" hidden>"#,
            r#"<ul class="combo-list" id="types-list" role="listbox" aria-label="Types d'article" hidden></ul>"#,
            "<template data-type-tick>",
            r#"data-type-picker data-search="/stocks/types""#,
        ] {
            assert!(html.contains(hook), "{hook}");
        }
        assert!(!html.contains("field-error"));
    }

    #[test]
    fn a_chosen_type_is_marked_and_its_id_carried() {
        let html = type_field(&TypeField {
            label: "Pâtes <fraîches>".into(),
            tag: "en:fresh-pastas".into(),
            ..TypeField::default()
        });
        assert!(html.contains(r#"value="Pâtes &lt;fraîches&gt;""#));
        assert!(html.contains(r#"aria-describedby="item-type-hint" class="picked"/>"#));
        assert!(html.contains(r#"name="item_type_tag" value="en:fresh-pastas""#));
        assert!(!html.contains("data-type-full"));
    }

    /// Several fields on one page (#1136, a ticket's lines): each its own
    /// ids and field names, numbered as the line's, and the wording of the
    /// page for a search that does not answer.
    #[test]
    fn a_field_of_a_line_is_numbered_as_its_line() {
        let html = type_field_in(
            &TypeField {
                label: "Lait".into(),
                tag: "en:milks".into(),
                note: Some("Proposé".into()),
                error: Some(TypeError::Unknown),
                ..TypeField::default()
            },
            "3",
            "Réessayez, ou importez sans type.",
        );
        for piece in [
            r#"data-type-picker data-search="/stocks/types" data-unavailable="Réessayez, ou importez sans type.">"#,
            r#"<label for="item-type-3">Type d'article</label>"#,
            r#"<input type="text" id="item-type-3" name="item_type.3" value="Lait""#,
            r#"list="types-3""#,
            r#"aria-describedby="item-type-hint-3 item-type-err-3 item-type-note-3" aria-invalid="true"/>"#,
            r#"aria-controls="types-list-3""#,
            r#"<ul class="combo-list" id="types-list-3""#,
            r#"<input type="hidden" name="item_type_tag.3" value="en:milks"/>"#,
            r#"<datalist id="types-3">"#,
            r#"id="item-type-err-3""#,
            r#"id="item-type-note-3""#,
            r#"<span class="muted" id="item-type-hint-3">"#,
            r#"<p class="sr-only" id="item-type-live-3" aria-live="polite">"#,
        ] {
            assert!(html.contains(piece), "{piece}\n{html}");
        }
        // The forms of /stocks/new and /stocks/:id/edit keep theirs.
        let html = type_field(&TypeField::default());
        assert!(
            html.contains(r#"<div class="field" data-type-picker data-search="/stocks/types">"#)
        );
        assert!(html.contains(r#"id="item-type" name="item_type" value="""#));
    }

    #[test]
    fn a_long_name_is_written_out_under_the_field() {
        let label = "Préparations de légumes en conserve, sans sucres ajoutés";
        let html = type_field(&TypeField {
            label: label.into(),
            tag: "en:x".into(),
            ..TypeField::default()
        });
        assert!(html.contains(&format!(
            r#"<span data-type-full><span class="muted">Type choisi :</span> {label}</span>"#
        )));
    }

    #[test]
    fn the_datalist_dedupes_and_escapes_its_suggestions() {
        let html = type_field(&TypeField {
            suggestions: found(&[
                ("en:a", "Lait"),
                ("non-food", "non alimentaire"),
                ("en:b", "lait"),
                ("en:c", "Riz & co"),
                ("en:d", " "),
            ]),
            ..TypeField::default()
        });
        assert!(html.contains(
            r#"<datalist id="types"><option value="Non alimentaire"></option><option value="Lait"></option><option value="Riz &amp; co"></option></datalist>"#
        ));
    }

    #[test]
    fn an_unknown_name_is_in_error_and_said_so() {
        let html = type_field(&TypeField {
            label: "Pâtes aliment".into(),
            tag: "en:pastas".into(),
            error: Some(TypeError::Unknown),
            ..TypeField::default()
        });
        assert!(html
            .contains(r#"aria-describedby="item-type-hint item-type-err" aria-invalid="true"/>"#));
        assert!(!html.contains("picked"));
        assert!(html.contains(r#"<span class="field-error" id="item-type-err">Ce type n'existe pas. Choisissez-en un dans la liste, ou videz le champ.</span>"#));
        let html = type_field(&TypeField {
            label: "Lait".into(),
            error: Some(TypeError::Unavailable),
            ..TypeField::default()
        });
        assert!(html.contains("Impossible de vérifier ce type pour le moment."));
    }

    fn scan(item_type: Option<ScannedType>, unmatched: Option<&str>) -> ScanResult {
        serde_json::from_value::<ScanResult>(serde_json::json!({
            "code": "3017620422003",
            "weighed": false,
            "product": null,
            "existing_item_id": null,
            "expires_on": null,
            "expires_on_source": null,
            "expires_on_category": null,
            "item_type": item_type,
            "unmatched_category": unmatched,
        }))
        .unwrap()
    }

    #[test]
    fn a_scan_prefills_the_type_it_recognized_and_says_from_where() {
        let field = scanned_field(&scan(
            Some(ScannedType {
                tag: "en:pastas".into(),
                label: "Pâtes alimentaires".into(),
                from_link: false,
                guess: None,
            }),
            None,
        ));
        assert_eq!(field.label, "Pâtes alimentaires");
        assert_eq!(field.tag, "en:pastas");
        assert_eq!(
            field.note.as_deref(),
            Some("Reconnu d'après le code-barres : vérifiez-le, vous pouvez le modifier.")
        );
        let html = type_field(&field);
        assert!(
            html.contains(r#"aria-describedby="item-type-hint item-type-note" class="picked"/>"#)
        );
        assert!(html.contains(r#"<span class="muted" id="item-type-note" data-type-note>Reconnu d'après le code-barres"#));

        let linked = scanned_field(&scan(
            Some(ScannedType {
                tag: "non-food".into(),
                label: "Non alimentaire".into(),
                from_link: true,
                guess: None,
            }),
            None,
        ));
        assert_eq!(linked.tag, "non-food");
        assert!(linked
            .note
            .unwrap()
            .starts_with("Le type que la famille a déjà donné"));
    }

    #[test]
    fn a_category_without_equivalent_leaves_the_field_empty_with_a_note() {
        let field = scanned_field(&scan(None, Some("en:sweet-spreads")));
        assert_eq!(field.label, "");
        assert_eq!(field.tag, "");
        assert_eq!(
            field.note.as_deref(),
            Some("La catégorie « en:sweet-spreads » du produit n'a pas d'équivalent : choisissez un type, ou laissez vide.")
        );
        assert_eq!(scanned_field(&scan(None, None)), TypeField::default());
    }

    fn guessed(tag: &str, label: &str, guess: TypeGuess) -> Option<ScannedType> {
        Some(ScannedType {
            tag: tag.into(),
            label: label.into(),
            from_link: false,
            guess: Some(guess),
        })
    }

    /// #1138: a type read from the product's name is prefilled, said to be
    /// one to confirm; « Non alimentaire » by default says so, and names
    /// the category without equivalent when there is one.
    #[test]
    fn a_scan_prefills_the_type_its_name_reads_as_to_be_confirmed() {
        let field = scanned_field(&scan(guessed("en:milks", "Laits", TypeGuess::Name), None));
        assert_eq!(
            (field.label.as_str(), field.tag.as_str()),
            ("Laits", "en:milks")
        );
        assert_eq!(field.note, Some(guess_note(TypeGuess::Name, "le nom")));
        let field = scanned_field(&scan(
            guessed("en:green-olives", "Olives vertes", TypeGuess::Suggestion),
            None,
        ));
        assert_eq!(
            field.note,
            Some(guess_note(TypeGuess::Suggestion, "le nom"))
        );
        let field = scanned_field(&scan(
            guessed(NON_FOOD, NON_FOOD_LABEL, TypeGuess::NonFood),
            None,
        ));
        assert_eq!(
            (field.label.as_str(), field.tag.as_str()),
            (NON_FOOD_LABEL, NON_FOOD)
        );
        assert_eq!(field.note, Some(guess_note(TypeGuess::NonFood, "le nom")));
        let field = scanned_field(&scan(
            guessed(NON_FOOD, NON_FOOD_LABEL, TypeGuess::NonFood),
            Some("en:sweet-spreads"),
        ));
        assert_eq!(
            field.note.as_deref(),
            Some("La catégorie « en:sweet-spreads » du produit n'a pas d'équivalent et son nom n'en donne aucun : « Non alimentaire » par défaut. Changez-le s'il s'agit d'un aliment.")
        );
    }

    #[test]
    fn each_guess_says_it_is_to_be_confirmed() {
        assert_eq!(
            guess_note(TypeGuess::Name, "le nom"),
            "Reconnu d'après le nom : vérifiez-le, vous pouvez le modifier."
        );
        assert_eq!(
            guess_note(TypeGuess::Suggestion, "le libellé du ticket"),
            "Suggéré d'après une partie du libellé du ticket : à confirmer, vous pouvez le modifier."
        );
        assert_eq!(
            guess_note(TypeGuess::NonFood, "le nom"),
            "Aucun type reconnu d'après le nom : « Non alimentaire » par défaut. Changez-le s'il s'agit d'un aliment."
        );
    }

    /// #1156: the texts to search are taken once each, case and spaces
    /// aside; a field is then read from their answers as `read` reads it.
    #[test]
    fn a_field_is_read_from_the_answers_of_its_search() {
        let pastas = found(&[
            ("en:pastas", "Pâtes"),
            ("en:fresh-pastas", "Pâtes fraîches"),
        ]);
        let mut answers = Answers::new();
        answers.insert(search_key("  PÂTES "), Some(pastas.clone()));
        answers.insert(search_key("Riz"), None);
        assert_eq!(search_key("  PÂTES "), "pâtes");
        assert_eq!(
            read_with("pâtes", "", &answers),
            Ok(Some("en:pastas".into()))
        );
        assert_eq!(read_with("", "en:pastas", &answers), Ok(None));
        assert_eq!(
            read_with("non alimentaire", "", &answers),
            Ok(Some(NON_FOOD.into()))
        );
        assert_eq!(
            read_with("Riz", "en:rices", &answers),
            Err((TypeError::Unavailable, vec![]))
        );
        // A text never searched reads as a search that did not answer.
        assert_eq!(
            read_with("Lait", "", &answers),
            Err((TypeError::Unavailable, vec![]))
        );
        answers.insert(search_key("Pâtes au blé"), Some(pastas.clone()));
        assert_eq!(
            read_with("Pâtes au blé", "en:pastas", &answers),
            Err((TypeError::Unknown, pastas))
        );
        // Too long to search: the hidden id stands for it.
        let long = "p".repeat(200);
        assert_eq!(
            read_with(&long, "en:pastas", &answers),
            Ok(Some("en:pastas".into()))
        );
    }

    /// #1156: a name takes a type only if it holds a word, as apps/api's
    /// `link_key` reads one — `d`, `de`, `du`, `des` are none, nor a
    /// leading `l`, `le`, `la`, `les`.
    #[test]
    fn a_name_holds_a_word_as_apps_api_keys_a_link() {
        for name in [
            "Pâtes",
            "LAIT 1/2 ÉCR.",
            "  œufs ",
            "3",
            "La vache qui rit",
            "Pomme de terre",
        ] {
            assert!(holds_a_word(name), "{name}");
        }
        for name in [
            "",
            "   ",
            "!!!",
            "*** — ***",
            "de",
            "Des",
            "d'",
            "Le",
            "les la",
            "L' de",
            "Le de la",
            "De la",
        ] {
            assert!(!holds_a_word(name), "{name}");
        }
    }

    /// The field that proposes a type as the name is typed names where to
    /// ask, for which family, and the name field it reads.
    #[test]
    fn a_field_that_proposes_says_where_to_ask() {
        let gid = Uuid::from_u128(7);
        let html = type_field(&TypeField {
            propose: Some(Propose {
                group: gid,
                from: "name",
            }),
            ..TypeField::default()
        });
        assert!(html.contains(&format!(
            r#"data-propose="/stocks/types/proposal" data-propose-group="{gid}" data-propose-from="name""#
        )));
        assert!(!type_field(&TypeField::default()).contains("data-propose"));
    }

    #[test]
    fn a_proposal_answers_its_type_and_note_or_nothing() {
        assert_eq!(
            proposal_json(guessed("en:milks", "Laits", TypeGuess::Name).as_ref()),
            serde_json::json!({
                "tag": "en:milks",
                "label": "Laits",
                "note": guess_note(TypeGuess::Name, "le nom"),
            })
        );
        let linked = ScannedType {
            tag: "en:pastas".into(),
            label: "Pâtes".into(),
            from_link: true,
            guess: None,
        };
        assert_eq!(
            proposal_json(Some(&linked))["note"],
            "Le type que la famille a déjà donné à ce nom : vous pouvez le modifier."
        );
        assert_eq!(proposal_json(None), serde_json::json!({}));
    }

    #[test]
    fn an_edit_opens_with_the_link_of_the_name() {
        let ingredient: ItemIngredient = serde_json::from_value(serde_json::json!({
            "recognized": true,
            "link": { "tag": "en:milks", "label": "Lait", "created_by": Uuid::nil() },
            "non_food": { "tag": "non-food", "label": "Non alimentaire" },
        }))
        .unwrap();
        let field = linked_field(Some(&ingredient));
        assert_eq!(
            (field.label.as_str(), field.tag.as_str()),
            ("Lait", "en:milks")
        );
        let unlinked: ItemIngredient =
            serde_json::from_value(serde_json::json!({ "recognized": false, "link": null }))
                .unwrap();
        assert_eq!(linked_field(Some(&unlinked)), TypeField::default());
        assert_eq!(linked_field(None), TypeField::default());
    }

    #[test]
    fn a_link_not_written_reads_as_the_article_page_s_error() {
        let unknown = serde_json::json!({ "error": "unknown_tag" });
        let none = serde_json::Value::Null;
        assert_eq!(
            link_error(reqwest::StatusCode::BAD_REQUEST, &unknown),
            "unknown_ingredient"
        );
        assert_eq!(
            link_error(reqwest::StatusCode::BAD_REQUEST, &none),
            "link_unavailable"
        );
        assert_eq!(
            link_error(reqwest::StatusCode::CONFLICT, &none),
            "link_limit"
        );
        assert_eq!(
            link_error(reqwest::StatusCode::FORBIDDEN, &none),
            "forbidden"
        );
        assert_eq!(
            link_error(reqwest::StatusCode::BAD_GATEWAY, &none),
            "link_unavailable"
        );
    }
}
