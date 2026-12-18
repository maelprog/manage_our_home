//! `/grocery-list/reception` (#472) — receiving the checked items of the
//! list into the stock, through apps/api's `stocks::reception` (#471).
//!
//! `GET` lists one line per checked item, pre-filled with apps/api's
//! proposal: quantity, unit, an empty expiry date with the expiry shortcuts
//! (`data-expiry-shortcuts`), the choice between adding to the existing
//! stock line and making a new one, and a box that leaves the item out.
//! `POST` checks the lines, sends the lot, and goes back to the list with a
//! notice that counts the articles that entered the stock; the items left
//! out stay on the list.
//!
//! No JavaScript is needed: one plain form, its fields numbered by line
//! (`quantity.0`, `mode.0`…). The form round-trips everything it shows (the
//! name and the label of the merge choice ride in hidden fields), so a line
//! in error is shown again with what was typed, without a second read of
//! the proposal.
//!
//! Each line carries the article's type (#1137, maquette validée le
//! 2026-12-16, `item_type::type_field_in`), between its name and its
//! quantity: pre-filled with the type apps/api proposes — the family's link
//! for its name, else the type of the stock line it would merge into, else
//! the type read from its name, « Non alimentaire » when nothing is (#1138)
//! — and a note saying where it comes from. apps/api writes it as the name's link
//! only for an article that makes a new line: one added to an existing line
//! leaves that line's type as it is, which the note says (user arbitration
//! of 2026-12-16). Before sending, each type changed is read again
//! (`resolve_types`); one no type bears comes back in error on its line.
//!
//! The lot is all or nothing on apps/api's side: before sending it, the
//! lines are checked here with the same rules (`validate_lines`), so the
//! error is shown on its line rather than as one refusal of the lot.

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use chrono::NaiveDate;
use manage_our_home_shared::dto::stocks::{
    ReceiveRequest, ReceivedItemRequest, ReceptionLine, ReceptionList, StockItemList,
    StockItemResponse,
};
use manage_our_home_shared::validation::stocks::{
    merge_target, normalize_unit, packs_hint, scanned_entry, ReceptionMode, StockCandidate,
    MAX_QUANTITY,
};
use uuid::Uuid;

use crate::app::{html_escape, shell_with_header, Width};
use crate::assets::Script;
use crate::layout::CurrentUser;
use crate::routes::account::allergies::Found;
use crate::routes::agenda::new::is_form_urlencoded;
use crate::routes::stocks::fields::{expiry_field, merge_label, mode_choice};
use crate::routes::stocks::fmt_num;
use crate::routes::stocks::item_type::{self, guess_note, type_field_in, TypeError, TypeField};
// The links' bound, as the till receipt's review keeps it.
use crate::routes::stocks::review::LINK_NAME_MAX;
use manage_our_home_shared::dto::stocks::{ScannedType, TypeGuess};
// Tested here since the reception's merge choice names its stock line so.
#[cfg(test)]
use crate::routes::stocks::fields::stock_summary;
use crate::state::{api_request_auth, AppState};

use super::{family_context, grocery_cookie, service_unavailable_page};

/// One line of the form, as shown and as submitted: every field is the
/// text of its input, parsed only by `validate_lines`.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct FormLine {
    pub grocery_item_id: Uuid,
    /// The article's name, shown, not editable (a hidden field).
    pub name: String,
    /// The wording of the « add to the existing stock » choice; empty when
    /// the proposal is a new line, which is then the only choice.
    pub merge_label: String,
    pub quantity: String,
    pub unit: String,
    pub expires_on: String,
    /// `None` for a value that is neither `merge` nor `new`: apps/api then
    /// applies its proposal.
    pub mode: Option<ReceptionMode>,
    pub excluded: bool,
    /// The packs of a scanned article the proposed quantity comes to (#824),
    /// « ≈ 1 paquet de 1 kg », shown under the unit; empty without one.
    /// It changes no value.
    pub pack_hint: String,
    /// « Type d'article » (#1137): its text, and the id the script or the
    /// proposal put beside it — once `resolve_types` has read it, the id of
    /// the type it holds.
    pub type_label: String,
    pub type_tag: String,
    /// The type apps/api proposed, its id and its label (hidden fields),
    /// and where it comes from.
    pub proposed: String,
    pub proposed_label: String,
    pub type_from: TypeFrom,
    /// The field in error once read, and what the search found; set by
    /// `resolve_types`, never posted.
    pub type_error: Option<(TypeError, Vec<Found>)>,
    /// The name of the stock line the article would merge into, as that
    /// line writes it (a hidden field): the one the note quotes when the
    /// type comes from it (#1156). Empty without one.
    pub stock_name: String,
}

/// Where the type a line proposes comes from (#1137).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum TypeFrom {
    /// None proposed.
    #[default]
    None,
    /// The family's link for the article's name.
    Link,
    /// The stock line the article would merge into.
    Stock,
    /// Read from the article's name alone, to be confirmed (#1138): its
    /// category, its suggestion, or « Non alimentaire » by default.
    Guess(TypeGuess),
}

impl TypeFrom {
    fn code(self) -> &'static str {
        match self {
            TypeFrom::None => "",
            TypeFrom::Link => "link",
            TypeFrom::Stock => "stock",
            TypeFrom::Guess(TypeGuess::Name) => "name",
            TypeFrom::Guess(TypeGuess::Suggestion) => "suggestion",
            TypeFrom::Guess(TypeGuess::NonFood) => "non_food",
        }
    }

    fn read(v: &str) -> Self {
        match v {
            "link" => TypeFrom::Link,
            "stock" => TypeFrom::Stock,
            "name" => TypeFrom::Guess(TypeGuess::Name),
            "suggestion" => TypeFrom::Guess(TypeGuess::Suggestion),
            "non_food" => TypeFrom::Guess(TypeGuess::NonFood),
            _ => TypeFrom::None,
        }
    }
}

/// What the type picker says to do when its search does not answer, on
/// this page.
const UNAVAILABLE: &str =
    "La recherche est indisponible. Réessayez, ou réceptionnez sans type : vous pourrez le poser plus tard sur la fiche.";

/// What the note adds when a type received as a new line also becomes the
/// existing line's (#1156).
const NEW_LINE_TOO: &str =
    " En nouvelle ligne, ce type devient aussi celui de la ligne existante, qui porte le même nom.";

/// Whether « Type d'article » still holds the type proposed, as proposed:
/// no search reads it again, and the note still says where it comes from.
pub(crate) fn untouched(line: &FormLine) -> bool {
    line.type_from != TypeFrom::None
        && !line.proposed.is_empty()
        && line.type_tag == line.proposed
        && line.type_label == line.proposed_label
}

/// The note under « Type d'article »: where the type proposed comes from,
/// while the field holds it; and, when the article may be added to an
/// existing line, that the type is then without effect (user arbitration
/// of 2026-12-16).
pub(crate) fn type_note(line: &FormLine) -> Option<String> {
    let may_merge = !line.merge_label.is_empty();
    let from = if untouched(line) {
        line.type_from
    } else {
        TypeFrom::None
    };
    // The stock line the type comes from, by its own name; a form posted
    // without it quotes the article's.
    let stock = if line.stock_name.is_empty() {
        &line.name
    } else {
        &line.stock_name
    };
    // The type goes to the name: received as a new line, an article gives
    // it to the existing line too (#1156) — unless it is that line's own
    // (`Stock`) or the family's (`Link`) already, or none is written.
    let too = match from {
        TypeFrom::Guess(_) | TypeFrom::None if !line.type_label.trim().is_empty() => NEW_LINE_TOO,
        _ => "",
    };
    match (from, may_merge) {
        (TypeFrom::Link, false) => Some(
            "Le type que la famille a déjà donné à ce nom : vous pouvez le modifier.".to_string(),
        ),
        (TypeFrom::Link, true) => Some(
            "Le type que la famille a déjà donné à ce nom : sans effet si vous l'ajoutez à la ligne existante, qui garde le sien.".to_string(),
        ),
        (TypeFrom::Stock, false) => Some(format!(
            "Repris de la ligne de stock « {stock} » : vous pouvez le modifier."
        )),
        (TypeFrom::Stock, true) => Some(format!(
            "Repris de la ligne de stock « {stock} » : sans effet si vous l'ajoutez à cette ligne."
        )),
        (TypeFrom::Guess(guess), false) => Some(guess_note(guess, "le nom")),
        (TypeFrom::Guess(guess), true) => Some(format!(
            "{} Sans effet si vous l'ajoutez à la ligne existante, qui garde le sien.{too}",
            guess_note(guess, "le nom")
        )),
        (TypeFrom::None, true) => Some(format!(
            "Sans effet si vous ajoutez à la ligne existante : elle garde son type.{too}"
        )),
        (TypeFrom::None, false) => None,
    }
}

/// The « Type d'article » of a line, as `item_type::type_field_in` draws
/// it: the datalist offers the type proposed, or, in error, what the
/// search found.
pub(crate) fn line_type_field(line: &FormLine) -> TypeField {
    let suggestions = match (&line.type_error, line.proposed.is_empty()) {
        (Some((_, found)), _) => found.clone(),
        (None, false) => vec![Found {
            tag: line.proposed.clone(),
            label: line.proposed_label.clone(),
        }],
        (None, true) => Vec::new(),
    };
    TypeField {
        label: line.type_label.clone(),
        tag: line.type_tag.clone(),
        note: type_note(line),
        error: line.type_error.as_ref().map(|(e, _)| *e),
        suggestions,
        propose: None,
    }
}

/// What stops a line from being received as typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineError {
    QuantityMustBePositive,
    QuantityTooLarge,
    InvalidDate,
    NoStockToMerge,
    /// « Type d'article » holds a name no type bears.
    TypeUnknown,
    /// The search that reads « Type d'article » did not answer.
    TypeUnavailable,
    /// A name past the links' bound with a type: the link would not be
    /// written.
    NameTooLongForType,
    /// A name without a word (`***`, `item_type::holds_a_word`) with a
    /// type: apps/api would refuse its link (#1156).
    NameWithoutWordForType,
}

impl LineError {
    fn text(self) -> &'static str {
        match self {
            LineError::QuantityMustBePositive => "La quantité doit être supérieure à zéro.",
            LineError::QuantityTooLarge => "La quantité ne peut pas dépasser 1 000 000 000.",
            LineError::InvalidDate => "La date de péremption n'est pas une date valide.",
            LineError::NoStockToMerge => {
                "Aucune ligne de stock de ce nom et de cette unité ne peut recevoir cet article (vérifiez l'unité, la date de péremption, et que la ligne créée plus haut est réceptionnée) : choisissez sinon « Nouvelle ligne de stock »."
            }
            LineError::TypeUnknown => {
                "Le type choisi n'existe pas : choisissez-en un dans la liste, ou videz le champ."
            }
            LineError::TypeUnavailable => {
                "Le type choisi n'a pas pu être vérifié : réessayez, ou videz le champ."
            }
            LineError::NameTooLongForType => {
                "Avec un type d'article, le nom ne peut pas dépasser 200 caractères : raccourcissez-le sur la liste de courses, ou videz le champ."
            }
            LineError::NameWithoutWordForType => {
                "Avec un type d'article, le nom doit contenir au moins un mot : renommez l'article sur la liste de courses, ou videz le champ."
            }
        }
    }
}

/// Why the lot is not sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LotError {
    /// One entry per line, `Some` on the lines in error.
    Lines(Vec<Option<LineError>>),
    /// Every line is left out.
    NothingToReceive,
}

/// The line the form shows for one proposal of apps/api.
pub(crate) fn form_line(line: &ReceptionLine) -> FormLine {
    let proposed = line.item_type.as_ref();
    FormLine {
        grocery_item_id: line.grocery_item_id,
        name: line.name.clone(),
        merge_label: merge_label(&line.name, line.mode, line.stock_item.as_ref()),
        quantity: fmt_num(line.quantity),
        unit: line.unit.clone(),
        expires_on: line.expires_on.map(|d| d.to_string()).unwrap_or_default(),
        mode: Some(line.mode),
        excluded: false,
        pack_hint: line.pack.as_ref().map(packs_hint).unwrap_or_default(),
        // The field holds the type proposed (#1137); empty when none is.
        type_label: proposed.map(|t| t.label.clone()).unwrap_or_default(),
        type_tag: proposed.map(|t| t.tag.clone()).unwrap_or_default(),
        proposed: proposed.map(|t| t.tag.clone()).unwrap_or_default(),
        proposed_label: proposed.map(|t| t.label.clone()).unwrap_or_default(),
        type_from: match proposed {
            Some(t) if t.from_link => TypeFrom::Link,
            Some(ScannedType {
                guess: Some(guess), ..
            }) => TypeFrom::Guess(*guess),
            Some(_) => TypeFrom::Stock,
            None => TypeFrom::None,
        },
        type_error: None,
        stock_name: line
            .stock_item
            .as_ref()
            .map(|s| s.name.clone())
            .unwrap_or_default(),
    }
}

/// Reads the numbered fields of the form back into lines, in their order.
/// A line without a valid item id is dropped; a repeated field keeps its
/// first occurrence.
pub(crate) fn parse_form(pairs: &[(String, String)]) -> Vec<FormLine> {
    use std::collections::btree_map::{BTreeMap, Entry};
    // line index → field name → value.
    let mut fields: BTreeMap<usize, BTreeMap<&str, &str>> = BTreeMap::new();
    for (key, value) in pairs {
        let Some((field, index)) = key.split_once('.') else {
            continue;
        };
        let Ok(index) = index.parse::<usize>() else {
            continue;
        };
        if let Entry::Vacant(slot) = fields.entry(index).or_default().entry(field) {
            slot.insert(value);
        }
    }
    fields
        .into_values()
        .filter_map(|f| {
            let text = |name: &str| f.get(name).map(|v| v.to_string()).unwrap_or_default();
            let grocery_item_id = f.get("id")?.trim().parse::<Uuid>().ok()?;
            Some(FormLine {
                grocery_item_id,
                name: text("name"),
                merge_label: text("merge_label"),
                quantity: text("quantity"),
                unit: text("unit"),
                expires_on: text("expires_on"),
                mode: match f.get("mode").copied() {
                    Some("merge") => Some(ReceptionMode::Merge),
                    Some("new") => Some(ReceptionMode::New),
                    _ => None,
                },
                excluded: f.contains_key("exclude"),
                pack_hint: text("pack_hint"),
                type_label: text("item_type"),
                type_tag: text("item_type_tag"),
                proposed: text("proposed"),
                proposed_label: text("proposed_label"),
                type_from: TypeFrom::read(f.get("type_from").copied().unwrap_or_default()),
                type_error: None,
                stock_name: text("stock_name"),
            })
        })
        .collect()
}

/// Checks the lines the way apps/api will (`stocks::reception`), and builds
/// the lot from those not left out. A `merge` must find a line to add to,
/// with the rule apps/api applies (`merge_target`): among the family's
/// stock (`stock`) and the new lines the earlier articles of the lot make.
/// An article named as a scanned line (`scanned`, the stock lines with a
/// barcode) is weighed in that line's unit when its own converts into it,
/// as apps/api enters it (`scanned_entry`, #824); it is sent as typed.
pub(crate) fn validate_lines(
    lines: &[FormLine],
    stock: &[StockCandidate<'_>],
    scanned: &[StockCandidate<'_>],
) -> Result<Vec<ReceivedItemRequest>, LotError> {
    // The units as apps/api stores them, so that the new lines of the lot
    // can be borrowed as candidates below.
    let units: Vec<String> = lines
        .iter()
        .map(|l| {
            let unit = normalize_unit(&l.unit);
            match l.quantity.trim().parse::<f64>() {
                Ok(q) if q > 0.0 && q <= MAX_QUANTITY => scanned_entry(&l.name, q, &unit, scanned)
                    .map(|(_, u)| u)
                    .unwrap_or(unit),
                _ => unit,
            }
        })
        .collect();
    let mut candidates = stock.to_vec();
    // The lines in error whose date does not read and which would make a
    // new line once corrected: a merge that could go into one of them is
    // not refused, it is checked again with the corrected form.
    let mut undated_in_error: Vec<StockCandidate<'_>> = Vec::new();
    let mut errors = Vec::with_capacity(lines.len());
    let mut lot = Vec::new();
    for (line, unit) in lines.iter().zip(&units) {
        if line.excluded {
            errors.push(None);
            continue;
        }
        let quantity = match line.quantity.trim().parse::<f64>() {
            Ok(q) if !q.is_finite() || q > MAX_QUANTITY => Err(LineError::QuantityTooLarge),
            Ok(q) if q > 0.0 => Ok(q),
            _ => Err(LineError::QuantityMustBePositive),
        };
        let expires_on = match line.expires_on.trim() {
            "" => Ok(None),
            d => d
                .parse::<NaiveDate>()
                .map(Some)
                .map_err(|_| LineError::InvalidDate),
        };
        let candidate = |expires_on| StockCandidate {
            id: line.grocery_item_id,
            name: &line.name,
            unit,
            expires_on,
        };
        let expires_on = match expires_on {
            Ok(d) => d,
            Err(e) => {
                if line.mode != Some(ReceptionMode::Merge) {
                    undated_in_error.push(candidate(None));
                }
                errors.push(Some(quantity.err().unwrap_or(e)));
                continue;
            }
        };
        // apps/api's rule (`plan`): a merge needs an eligible line, and an
        // article that makes a new line is one for the articles after it —
        // in error here or not, since the lot goes once it is corrected.
        let target = merge_target(&line.name, unit, expires_on, &candidates);
        let new_line = match line.mode {
            Some(ReceptionMode::Merge) => false,
            Some(ReceptionMode::New) => true,
            None => target.is_none(),
        };
        if new_line {
            candidates.push(candidate(expires_on));
        }
        let quantity = match quantity {
            Ok(q) => q,
            Err(e) => {
                errors.push(Some(e));
                continue;
            }
        };
        if line.mode == Some(ReceptionMode::Merge) && target.is_none() {
            let pending = merge_target(&line.name, unit, None, &undated_in_error).is_some();
            errors.push((!pending).then_some(LineError::NoStockToMerge));
            continue;
        }
        // The type last (#1137), as apps/api checks it: an empty field, or
        // one whose text no id stands for yet, sends none.
        match line.type_error {
            Some((TypeError::Unknown, _)) => {
                errors.push(Some(LineError::TypeUnknown));
                continue;
            }
            Some((TypeError::Unavailable, _)) => {
                errors.push(Some(LineError::TypeUnavailable));
                continue;
            }
            None => {}
        }
        let item_type = match (line.type_label.trim(), line.type_tag.trim()) {
            ("", _) | (_, "") => None,
            (_, tag) => Some(tag.to_string()),
        };
        // In apps/api's order (`validate_link`): a word, then the bound.
        if item_type.is_some() && !item_type::holds_a_word(&line.name) {
            errors.push(Some(LineError::NameWithoutWordForType));
            continue;
        }
        if item_type.is_some() && line.name.trim().chars().count() > LINK_NAME_MAX {
            errors.push(Some(LineError::NameTooLongForType));
            continue;
        }
        errors.push(None);
        lot.push(ReceivedItemRequest {
            grocery_item_id: line.grocery_item_id,
            name: None,
            quantity: Some(quantity),
            // Sent even empty: apps/api normalizes an empty unit to
            // « unité », where an absent one would take the list's.
            unit: Some(line.unit.trim().to_string()),
            expires_on,
            mode: line.mode,
            item_type,
        });
    }
    if errors.iter().any(Option::is_some) {
        Err(LotError::Lines(errors))
    } else if lot.is_empty() {
        Err(LotError::NothingToReceive)
    } else {
        Ok(lot)
    }
}

/// The body of the page: the form, or a sentence when nothing is checked.
pub(crate) fn page_body(lines: &[FormLine], errors: &[Option<LineError>], banner: &str) -> String {
    let head = format!(
        r#"<p><a href="/grocery-list">← Retour à la liste de courses</a></p>
<h1>Réception des courses</h1>
{banner}"#
    );
    if lines.is_empty() {
        return format!(
            r#"{head}<p>Aucun article coché à réceptionner : cochez sur la liste les articles achetés.</p>
<a class="btn secondary" href="/grocery-list">Retour à la liste de courses</a>"#
        );
    }
    let fieldsets: String = lines
        .iter()
        .enumerate()
        .map(|(i, line)| line_fieldset(i, line, errors.get(i).copied().flatten()))
        .collect();
    format!(
        r#"{head}<p class="muted">Vérifiez les quantités et ajoutez les dates de péremption : à la validation, les articles entrent en stock et quittent la liste. Un article « Ne pas réceptionner » reste sur la liste.</p>
<form method="post" action="/grocery-list/reception">
{fieldsets}<button type="submit">Réceptionner</button>
</form>
{types}"#,
        types = Script::TypePicker.tag(),
    )
}

/// One line of the form, its fields numbered `i`.
fn line_fieldset(i: usize, line: &FormLine, error: Option<LineError>) -> String {
    let error = error
        .map(|e| format!("<p class=\"field-error\">{}</p>\n", html_escape(e.text())))
        .unwrap_or_default();
    // The packs' hint (#824), under the unit, which the quantity names.
    let (described, hint) = if line.pack_hint.is_empty() {
        (String::new(), String::new())
    } else {
        (
            format!(r#" aria-describedby="hint.{i}""#),
            format!(
                "<p class=\"muted\" id=\"hint.{i}\">{}</p>\n",
                html_escape(&line.pack_hint)
            ),
        )
    };
    format!(
        r#"<fieldset class="card">
<legend>{name}</legend>
{error}<input type="hidden" name="id.{i}" value="{id}"/>
<input type="hidden" name="name.{i}" value="{name}"/>
<input type="hidden" name="merge_label.{i}" value="{merge_label}"/>
<input type="hidden" name="pack_hint.{i}" value="{pack_hint}"/>
<input type="hidden" name="proposed.{i}" value="{proposed}"/>
<input type="hidden" name="proposed_label.{i}" value="{proposed_label}"/>
<input type="hidden" name="type_from.{i}" value="{type_from}"/>
<input type="hidden" name="stock_name.{i}" value="{stock_name}"/>
{type_field}
<label>Quantité <input type="number" name="quantity.{i}" step="any" value="{quantity}"{described}/></label>
<label>Unité <input type="text" name="unit.{i}" value="{unit}" placeholder="unité si vide (ex. kg, L)"/></label>
{hint}{expiry}
{mode}
<label class="field inline"><input type="checkbox" name="exclude.{i}"{excluded}/> Ne pas réceptionner</label>
</fieldset>
"#,
        name = html_escape(&line.name),
        id = line.grocery_item_id,
        merge_label = html_escape(&line.merge_label),
        pack_hint = html_escape(&line.pack_hint),
        proposed = html_escape(&line.proposed),
        proposed_label = html_escape(&line.proposed_label),
        type_from = line.type_from.code(),
        stock_name = html_escape(&line.stock_name),
        type_field = type_field_in(&line_type_field(line), &i.to_string(), UNAVAILABLE),
        quantity = html_escape(&line.quantity),
        unit = html_escape(&line.unit),
        expiry = expiry_field(i, &line.expires_on),
        mode = mode_choice(i, &line.merge_label, line.mode, ""),
        excluded = if line.excluded { " checked" } else { "" },
    )
}

/// The banner for an error of the whole lot: one apps/api refused it with,
/// or one found here.
fn banner(code: &str) -> String {
    let text = match code {
        "lines" => "Certains articles ne peuvent pas être réceptionnés tels quels : corrigez les lignes signalées.",
        "items_required" => "Tous les articles sont exclus : il n'y a rien à réceptionner.",
        "not_found" => "Un des articles n'est plus sur la liste : rechargez la page de réception.",
        "no_stock_to_merge" => "Un article ne peut plus être ajouté au stock existant : choisissez « Nouvelle ligne de stock » pour lui.",
        "quantity_too_large" => "Une quantité, ou le stock qu'elle complète, dépasserait 1 000 000 000.",
        "quantity_must_be_positive" => "Chaque quantité doit être supérieure à zéro.",
        "name_required" => "Un des articles n'a pas de nom : renommez-le sur la liste de courses.",
        "duplicate_grocery_item" => "Un article figure deux fois dans le formulaire : rechargez la page de réception.",
        "unknown_tag" => "Un type d'article choisi n'existe plus : choisissez-en un autre, ou videz le champ.",
        "name_too_long" => "Avec un type d'article, le nom d'un article ne peut pas dépasser 200 caractères : raccourcissez-le sur la liste de courses, ou videz le champ.",
        "link_limit_reached" => "La famille a enregistré le nombre maximal de types d'article : réceptionnez ces articles sans type, ou retirez des types depuis la fiche des articles.",
        "forbidden" => "Vous n'avez pas les droits nécessaires pour cette action.",
        _ => "Service momentanément indisponible, merci de réessayer.",
    };
    format!(r#"<p class="notice error">{}</p>"#, html_escape(text))
}

fn render(header: &str, body: &str) -> Html<String> {
    Html(shell_with_header(
        Width::Form,
        "Réception des courses",
        header,
        body,
    ))
}

/// `GET /grocery-list/reception`: one line per checked item, as apps/api
/// proposes it.
pub async fn get(
    CurrentUser(me): CurrentUser,
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    let Some(fam) = family_context(&state, &headers, &me, "/grocery-list/reception").await else {
        return Redirect::to("/groups/new").into_response();
    };
    let cookie = grocery_cookie(&headers);
    let proposals = match api_request_auth(
        &state,
        reqwest::Method::GET,
        &format!("/groups/{}/stock-items/reception", fam.gid),
        cookie.as_deref(),
        None,
    )
    .await
    {
        Ok(resp) if resp.status == reqwest::StatusCode::OK => {
            match serde_json::from_value::<ReceptionList>(resp.body) {
                Ok(list) => list.items,
                Err(_) => return service_unavailable_page().into_response(),
            }
        }
        Ok(resp) if resp.status == reqwest::StatusCode::UNAUTHORIZED => {
            return Redirect::to("/login").into_response()
        }
        Ok(_) | Err(_) => return service_unavailable_page().into_response(),
    };
    let lines: Vec<FormLine> = proposals.iter().map(form_line).collect();
    render(&fam.header, &page_body(&lines, &[], "")).into_response()
}

/// The family's stock lines, which a `merge` is checked against; `None`
/// when they cannot be read. Also the import of a till receipt's
/// (`stocks::review::import`).
pub(crate) async fn stock_lines(
    state: &AppState,
    gid: Uuid,
    cookie: Option<&str>,
) -> Option<Vec<StockItemResponse>> {
    match api_request_auth(
        state,
        reqwest::Method::GET,
        &format!("/groups/{gid}/stock-items"),
        cookie,
        None,
    )
    .await
    {
        Ok(resp) if resp.status == reqwest::StatusCode::OK => {
            serde_json::from_value::<StockItemList>(resp.body)
                .ok()
                .map(|l| l.items)
        }
        _ => None,
    }
}

/// The texts « Type d'article » is searched for (#1156), once each
/// (`item_type::search_key`): on the lines received whose type is no
/// longer the one proposed, those that take a search
/// (`item_type::needs_search`).
pub(crate) fn type_searches(lines: &[FormLine]) -> Vec<String> {
    once_each(
        lines
            .iter()
            .filter(|l| !l.excluded && !untouched(l) && item_type::needs_search(&l.type_label)),
    )
}

/// The texts of `lines`' types, once each, case aside.
fn once_each<'a>(lines: impl Iterator<Item = &'a FormLine>) -> Vec<String> {
    let mut keys = std::collections::BTreeSet::new();
    lines
        .map(|l| l.type_label.trim().to_string())
        .filter(|label| keys.insert(item_type::search_key(label)))
        .collect()
}

/// Reads « Type d'article » on each line received whose type is no longer
/// the one proposed, from the `answers` of [`type_searches`]
/// (`item_type::read_with`): `type_tag` then holds the type read, or, with
/// no id left, the line its `type_error` (#1156).
pub(crate) fn apply_types(lines: &mut [FormLine], answers: &item_type::Answers) {
    for line in lines.iter_mut().filter(|l| !l.excluded) {
        if untouched(line) {
            continue;
        }
        match item_type::read_with(&line.type_label, &line.type_tag, answers) {
            Ok(tag) => line.type_tag = tag.unwrap_or_default(),
            Err(error) => {
                line.type_tag.clear();
                line.type_error = Some(error);
            }
        }
    }
}

/// Whether `line` sends a type whose text a search can check again.
fn sends_searchable_type(line: &FormLine) -> bool {
    !line.excluded
        && !line.type_tag.trim().is_empty()
        && line.type_tag != item_type::NON_FOOD
        && item_type::needs_search(&line.type_label)
}

/// After apps/api refused a type it does not know (`unknown_tag`, #1156):
/// the texts of every type sent, the ones proposed included, to search
/// again, once each.
pub(crate) fn sent_type_searches(lines: &[FormLine]) -> Vec<String> {
    once_each(lines.iter().filter(|l| sends_searchable_type(l)))
}

/// The lines whose type sent no search for its text bears any more, from
/// the `answers` of [`sent_type_searches`]: each in error, with no id left
/// and what was found offered. A search that did not answer points at no
/// line; « Non alimentaire » is always one.
pub(crate) fn gone_types(
    lines: &mut [FormLine],
    answers: &item_type::Answers,
) -> Vec<Option<LineError>> {
    lines
        .iter_mut()
        .map(|line| {
            if !sends_searchable_type(line) {
                return None;
            }
            let found = answers
                .get(&item_type::search_key(&line.type_label))?
                .as_ref()?;
            if found.iter().any(|f| f.tag == line.type_tag) {
                return None;
            }
            line.type_tag.clear();
            line.type_error = Some((TypeError::Unknown, found.clone()));
            Some(LineError::TypeUnknown)
        })
        .collect()
}

/// `labels` searched, once each, by their [`item_type::search_key`].
async fn search_all(
    state: &AppState,
    cookie: Option<&str>,
    labels: Vec<String>,
) -> item_type::Answers {
    let mut answers = item_type::Answers::new();
    for label in labels {
        let found = item_type::search(state, cookie, &label).await;
        answers.insert(item_type::search_key(&label), found);
    }
    answers
}

/// Reads « Type d'article » on each line received (#1137), as the article
/// forms read it (`item_type::choose`): a type left as proposed is taken as
/// it is; any other text is searched, once per text ([`type_searches`],
/// [`apply_types`]).
async fn resolve_types(state: &AppState, cookie: Option<&str>, lines: &mut [FormLine]) {
    let answers = search_all(state, cookie, type_searches(lines)).await;
    apply_types(lines, &answers);
}

/// `POST /grocery-list/reception`: checks the lines, sends the lot, and
/// goes back to the list counting the articles received. A line in error,
/// or a lot apps/api refuses, shows the form again as it was typed.
pub async fn post(
    CurrentUser(me): CurrentUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    raw_body: axum::body::Bytes,
) -> Response {
    if !is_form_urlencoded(&headers) {
        return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
    }
    let Some(fam) = family_context(&state, &headers, &me, "/grocery-list/reception").await else {
        return Redirect::to("/groups/new").into_response();
    };
    let Ok(pairs) = serde_urlencoded::from_bytes::<Vec<(String, String)>>(&raw_body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let mut lines = parse_form(&pairs);
    let cookie = grocery_cookie(&headers);
    resolve_types(&state, cookie.as_deref(), &mut lines).await;
    let again = |status: StatusCode, errors: &[Option<LineError>], code: &str| {
        (
            status,
            render(&fam.header, &page_body(&lines, errors, &banner(code))),
        )
            .into_response()
    };
    if lines.is_empty() {
        return again(StatusCode::UNPROCESSABLE_ENTITY, &[], "items_required");
    }

    let Some(stock) = stock_lines(&state, fam.gid, cookie.as_deref()).await else {
        return again(StatusCode::SERVICE_UNAVAILABLE, &[], "unavailable");
    };
    let candidates: Vec<StockCandidate<'_>> = stock
        .iter()
        .map(|s| StockCandidate {
            id: s.id,
            name: &s.name,
            unit: &s.unit,
            expires_on: s.expires_on,
        })
        .collect();
    let scanned: Vec<StockCandidate<'_>> = stock
        .iter()
        .zip(&candidates)
        .filter(|(s, _)| s.barcode.is_some())
        .map(|(_, c)| *c)
        .collect();
    let items = match validate_lines(&lines, &candidates, &scanned) {
        Ok(items) => items,
        Err(LotError::Lines(errors)) => {
            return again(StatusCode::UNPROCESSABLE_ENTITY, &errors, "lines")
        }
        Err(LotError::NothingToReceive) => {
            return again(StatusCode::UNPROCESSABLE_ENTITY, &[], "items_required")
        }
    };

    let result = api_request_auth(
        &state,
        reqwest::Method::POST,
        &format!("/groups/{}/stock-items/reception", fam.gid),
        cookie.as_deref(),
        Some(serde_json::to_value(ReceiveRequest { items }).unwrap()),
    )
    .await;
    match result {
        Ok(resp) if resp.status == reqwest::StatusCode::OK => {
            // An answer that does not read leaves the count out, and the
            // notice says the articles entered without a number.
            let target = match serde_json::from_value::<ReceptionList>(resp.body) {
                Ok(l) => format!("/grocery-list?notice=received&received={}", l.items.len()),
                Err(_) => "/grocery-list?notice=received".to_string(),
            };
            Redirect::to(&target).into_response()
        }
        // The session ended between the form and its sending.
        Ok(resp) if resp.status == reqwest::StatusCode::UNAUTHORIZED => {
            Redirect::to("/login").into_response()
        }
        Ok(resp) => {
            let status = if resp.status.is_server_error() {
                StatusCode::SERVICE_UNAVAILABLE
            } else {
                StatusCode::UNPROCESSABLE_ENTITY
            };
            let code = match resp.status {
                reqwest::StatusCode::NOT_FOUND => "not_found",
                reqwest::StatusCode::FORBIDDEN => "forbidden",
                _ => resp
                    .body
                    .get("error")
                    .and_then(|e| e.as_str())
                    .unwrap_or("unavailable"),
            };
            // A type gone since it was read (#1156): pointed at on its
            // line, when a search finds which.
            if code == "unknown_tag" {
                let answers =
                    search_all(&state, cookie.as_deref(), sent_type_searches(&lines)).await;
                let mut rechecked = lines.clone();
                let errors = gone_types(&mut rechecked, &answers);
                if errors.iter().any(Option::is_some) {
                    let body = page_body(&rechecked, &errors, &banner(code));
                    return (status, render(&fam.header, &body)).into_response();
                }
            }
            again(status, &[], code)
        }
        Err(_) => again(StatusCode::SERVICE_UNAVAILABLE, &[], "unavailable"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use manage_our_home_shared::validation::stocks::ExpiryStatus;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn date(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn line(n: u128, name: &str, mode: ReceptionMode) -> FormLine {
        FormLine {
            grocery_item_id: id(n),
            name: name.into(),
            merge_label: if mode == ReceptionMode::Merge {
                "Ajouter au stock existant (1 L)".into()
            } else {
                String::new()
            },
            quantity: "2".into(),
            unit: "L".into(),
            expires_on: String::new(),
            mode: Some(mode),
            excluded: false,
            pack_hint: String::new(),
            ..FormLine::default()
        }
    }

    fn stock_item(
        n: u128,
        name: &str,
        unit: &str,
        expires_on: Option<NaiveDate>,
    ) -> StockItemResponse {
        StockItemResponse {
            id: id(n),
            group_id: id(900),
            created_by: id(901),
            name: name.into(),
            category: None,
            quantity: 1.0,
            unit: unit.into(),
            reorder_threshold: None,
            low_stock: false,
            expires_on,
            expiry_status: ExpiryStatus::Unknown,
            barcode: None,
            planned_usage: None,
        }
    }

    fn candidate<'a>(
        n: u128,
        name: &'a str,
        unit: &'a str,
        expires_on: Option<NaiveDate>,
    ) -> StockCandidate<'a> {
        StockCandidate {
            id: id(n),
            name,
            unit,
            expires_on,
        }
    }

    fn pairs(raw: &[(&str, &str)]) -> Vec<(String, String)> {
        raw.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    // -- form_line ------------------------------------------------------------

    #[test]
    fn a_merge_proposal_names_the_stock_line_it_adds_to() {
        let proposal = ReceptionLine {
            grocery_item_id: id(1),
            name: "Lait".into(),
            quantity: 2.0,
            unit: "L".into(),
            expires_on: None,
            mode: ReceptionMode::Merge,
            stock_item: Some(stock_item(10, "Lait", "L", Some(date("2026-11-12")))),
            pack: None,
            item_type: None,
        };
        let l = form_line(&proposal);
        assert_eq!(l.grocery_item_id, id(1));
        assert_eq!(l.name, "Lait");
        assert_eq!(l.quantity, "2");
        assert_eq!(l.unit, "L");
        assert_eq!(l.expires_on, "");
        assert_eq!(l.mode, Some(ReceptionMode::Merge));
        assert!(!l.excluded);
        assert_eq!(
            l.merge_label,
            "Ajouter au stock existant (1 L, péremption le 12/11/2026)"
        );
    }

    #[test]
    fn an_undated_stock_line_is_named_by_its_quantity() {
        let proposal = ReceptionLine {
            grocery_item_id: id(1),
            name: "Riz".into(),
            quantity: 0.5,
            unit: "kg".into(),
            expires_on: None,
            mode: ReceptionMode::Merge,
            stock_item: Some(stock_item(10, "Riz", "kg", None)),
            pack: None,
            item_type: None,
        };
        let l = form_line(&proposal);
        assert_eq!(l.quantity, "0.5");
        assert_eq!(l.merge_label, "Ajouter au stock existant (1 kg)");
    }

    #[test]
    fn a_stock_line_writes_its_quantity_as_the_stock_list_does() {
        let mut pates = stock_item(11, "Pâtes", "paquet", None);
        pates.quantity = 2.0;
        assert_eq!(stock_summary(&pates), "2 paquets");
        let mut oeufs = stock_item(12, "Œufs", "unité", None);
        oeufs.quantity = 6.0;
        assert_eq!(stock_summary(&oeufs), "6");
        let mut riz = stock_item(13, "Riz", "kg", None);
        riz.quantity = 1.5;
        assert_eq!(stock_summary(&riz), "1,5 kg");
    }

    #[test]
    fn a_merge_into_the_lot_names_the_line_made_above() {
        let proposal = ReceptionLine {
            grocery_item_id: id(2),
            name: "Lait".into(),
            quantity: 1.0,
            unit: "L".into(),
            expires_on: None,
            mode: ReceptionMode::Merge,
            stock_item: None,
            pack: None,
            item_type: None,
        };
        assert_eq!(
            form_line(&proposal).merge_label,
            "Ajouter à la ligne « Lait » créée plus haut"
        );
    }

    #[test]
    fn a_new_proposal_offers_no_merge() {
        let proposal = ReceptionLine {
            grocery_item_id: id(1),
            name: "Pain".into(),
            quantity: 1.0,
            unit: "unité".into(),
            expires_on: None,
            mode: ReceptionMode::New,
            stock_item: None,
            pack: None,
            item_type: None,
        };
        let l = form_line(&proposal);
        assert_eq!(l.merge_label, "");
        assert_eq!(l.mode, Some(ReceptionMode::New));
    }

    // -- parse_form -----------------------------------------------------------

    #[test]
    fn the_numbered_fields_come_back_as_lines_in_their_order() {
        let a = id(1).to_string();
        let b = id(2).to_string();
        let lines = parse_form(&pairs(&[
            ("id.1", &b),
            ("name.1", "Pain"),
            ("merge_label.1", ""),
            ("quantity.1", "1"),
            ("unit.1", "unité"),
            ("expires_on.1", ""),
            ("mode.1", "new"),
            ("exclude.1", "on"),
            ("id.0", &a),
            ("name.0", "Lait"),
            ("merge_label.0", "Ajouter au stock existant (1 L)"),
            ("quantity.0", "2"),
            ("unit.0", "L"),
            ("expires_on.0", "2026-11-12"),
            ("mode.0", "merge"),
        ]));
        assert_eq!(
            lines,
            vec![
                FormLine {
                    grocery_item_id: id(1),
                    name: "Lait".into(),
                    merge_label: "Ajouter au stock existant (1 L)".into(),
                    quantity: "2".into(),
                    unit: "L".into(),
                    expires_on: "2026-11-12".into(),
                    mode: Some(ReceptionMode::Merge),
                    excluded: false,
                    pack_hint: String::new(),
                    ..FormLine::default()
                },
                FormLine {
                    grocery_item_id: id(2),
                    name: "Pain".into(),
                    merge_label: String::new(),
                    quantity: "1".into(),
                    unit: "unité".into(),
                    expires_on: String::new(),
                    mode: Some(ReceptionMode::New),
                    excluded: true,
                    pack_hint: String::new(),
                    ..FormLine::default()
                },
            ]
        );
    }

    #[test]
    fn indices_are_ordered_as_numbers() {
        let ids: Vec<String> = (0..12).map(|n| id(n).to_string()).collect();
        let raw: Vec<(String, String)> = ids
            .iter()
            .enumerate()
            .rev()
            .map(|(i, v)| (format!("id.{i}"), v.clone()))
            .collect();
        let lines = parse_form(&raw);
        let got: Vec<Uuid> = lines.iter().map(|l| l.grocery_item_id).collect();
        assert_eq!(got, (0..12).map(id).collect::<Vec<_>>());
    }

    #[test]
    fn a_line_without_a_valid_id_is_dropped() {
        let lines = parse_form(&pairs(&[
            ("id.0", "not-a-uuid"),
            ("quantity.0", "2"),
            ("quantity.1", "3"),
            ("id.x", &id(3).to_string()),
        ]));
        assert!(lines.is_empty(), "{lines:?}");
    }

    #[test]
    fn an_unknown_mode_reads_as_the_proposal() {
        let lines = parse_form(&pairs(&[("id.0", &id(1).to_string()), ("mode.0", "both")]));
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].mode, None);
        assert_eq!(lines[0].quantity, "");
        assert!(!lines[0].excluded);
    }

    #[test]
    fn a_repeated_field_keeps_its_first_occurrence() {
        let lines = parse_form(&pairs(&[
            ("id.0", &id(1).to_string()),
            ("id.0", &id(2).to_string()),
            ("quantity.0", "2"),
            ("quantity.0", "5"),
        ]));
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].grocery_item_id, id(1));
        assert_eq!(lines[0].quantity, "2");
    }

    // -- validate_lines -------------------------------------------------------

    #[test]
    fn valid_lines_become_the_lot_and_excluded_ones_stay_out() {
        let mut lait = line(1, "Lait", ReceptionMode::Merge);
        lait.quantity = " 1.5 ".into();
        lait.unit = " L ".into();
        let mut pain = line(2, "Pain", ReceptionMode::New);
        pain.excluded = true;
        let mut oeufs = line(3, "Œufs", ReceptionMode::New);
        oeufs.unit = "".into();
        oeufs.expires_on = "2026-11-20".into();
        let stock = [candidate(10, "Lait", "L", None)];
        assert_eq!(
            validate_lines(&[lait, pain, oeufs], &stock, &[]),
            Ok(vec![
                ReceivedItemRequest {
                    grocery_item_id: id(1),
                    name: None,
                    quantity: Some(1.5),
                    unit: Some("L".into()),
                    expires_on: None,
                    mode: Some(ReceptionMode::Merge),
                    item_type: None,
                },
                ReceivedItemRequest {
                    grocery_item_id: id(3),
                    name: None,
                    quantity: Some(2.0),
                    // An emptied unit is sent empty: apps/api normalizes it
                    // to « unité », as a stock creation does, instead of
                    // falling back on the list's.
                    unit: Some(String::new()),
                    expires_on: Some(date("2026-11-20")),
                    mode: Some(ReceptionMode::New),
                    item_type: None,
                },
            ])
        );
    }

    #[test]
    fn a_quantity_must_be_positive() {
        for q in ["", "  ", "abc", "0", "-1", "0.0"] {
            let mut l = line(1, "Pain", ReceptionMode::New);
            l.quantity = q.into();
            assert_eq!(
                validate_lines(&[l], &[], &[]),
                Err(LotError::Lines(vec![Some(
                    LineError::QuantityMustBePositive
                )])),
                "{q:?}"
            );
        }
    }

    #[test]
    fn a_quantity_is_bounded() {
        for q in ["1000000001", "1e10", "inf", "NaN"] {
            let mut l = line(1, "Pain", ReceptionMode::New);
            l.quantity = q.into();
            assert_eq!(
                validate_lines(&[l], &[], &[]),
                Err(LotError::Lines(vec![Some(LineError::QuantityTooLarge)])),
                "{q:?}"
            );
        }
        let mut l = line(1, "Pain", ReceptionMode::New);
        l.quantity = "1000000000".into();
        assert!(validate_lines(&[l], &[], &[]).is_ok());
    }

    #[test]
    fn a_date_must_be_a_calendar_day() {
        for d in ["12/11/2026", "2026-02-30", "demain"] {
            let mut l = line(1, "Pain", ReceptionMode::New);
            l.expires_on = d.into();
            assert_eq!(
                validate_lines(&[l], &[], &[]),
                Err(LotError::Lines(vec![Some(LineError::InvalidDate)])),
                "{d:?}"
            );
        }
    }

    #[test]
    fn a_merge_with_another_date_than_the_stock_line_has_nothing_to_merge_into() {
        let mut l = line(1, "Lait", ReceptionMode::Merge);
        l.expires_on = "2026-11-20".into();
        let stock = [candidate(10, "Lait", "L", Some(date("2026-11-12")))];
        assert_eq!(
            validate_lines(&[l.clone()], &stock, &[]),
            Err(LotError::Lines(vec![Some(LineError::NoStockToMerge)]))
        );
        // The same date as the line, or no date, merges.
        l.expires_on = "2026-11-12".into();
        assert!(validate_lines(&[l.clone()], &stock, &[]).is_ok());
        l.expires_on = String::new();
        assert!(validate_lines(&[l], &stock, &[]).is_ok());
    }

    #[test]
    fn a_merge_finds_any_eligible_stock_line() {
        // Two lines of milk: the proposal named the earliest, the date typed
        // is the other's — apps/api merges into that one.
        let mut l = line(1, "Lait", ReceptionMode::Merge);
        l.expires_on = "2026-11-20".into();
        let stock = [
            candidate(10, "Lait", "L", Some(date("2026-11-12"))),
            candidate(11, "lait ", "L", Some(date("2026-11-20"))),
        ];
        assert!(validate_lines(&[l], &stock, &[]).is_ok());
    }

    #[test]
    fn a_merge_reads_the_unit_as_apps_api_normalizes_it() {
        let mut l = line(1, "Pain", ReceptionMode::Merge);
        l.unit = "".into();
        let stock = [candidate(10, "Pain", "unité", None)];
        assert!(validate_lines(&[l.clone()], &stock, &[]).is_ok());
        l.unit = "kg".into();
        assert_eq!(
            validate_lines(&[l], &stock, &[]),
            Err(LotError::Lines(vec![Some(LineError::NoStockToMerge)]))
        );
    }

    #[test]
    fn a_merge_may_go_into_a_line_made_earlier_in_the_lot() {
        let first = line(1, "Lait", ReceptionMode::New);
        let second = line(2, "Lait", ReceptionMode::Merge);
        assert!(validate_lines(&[first.clone(), second.clone()], &[], &[]).is_ok());
        // Not into one made later, nor into one left out.
        assert_eq!(
            validate_lines(&[second.clone(), first.clone()], &[], &[]),
            Err(LotError::Lines(vec![Some(LineError::NoStockToMerge), None]))
        );
        let mut out = first;
        out.excluded = true;
        assert_eq!(
            validate_lines(&[out, second], &[], &[]),
            Err(LotError::Lines(vec![None, Some(LineError::NoStockToMerge)]))
        );
    }

    #[test]
    fn an_excluded_line_is_not_checked() {
        let mut l = line(1, "Pain", ReceptionMode::Merge);
        l.quantity = "abc".into();
        l.expires_on = "demain".into();
        l.excluded = true;
        let ok = line(2, "Riz", ReceptionMode::New);
        assert_eq!(
            validate_lines(&[l, ok], &[], &[]).map(|lot| lot.len()),
            Ok(1)
        );
    }

    #[test]
    fn a_merge_into_a_line_made_above_that_is_in_error_is_not_refused() {
        // Two « Lait » without stock: the first makes the line, the second
        // adds to it. An error on the first is its own, not the second's.
        let mut first = line(1, "Lait", ReceptionMode::New);
        first.quantity = "0".into();
        let second = line(2, "Lait", ReceptionMode::Merge);
        assert_eq!(
            validate_lines(&[first, second.clone()], &[], &[]),
            Err(LotError::Lines(vec![
                Some(LineError::QuantityMustBePositive),
                None
            ]))
        );
        // Its date unreadable, the first may still make the line.
        let mut first = line(1, "Lait", ReceptionMode::New);
        first.expires_on = "demain".into();
        assert_eq!(
            validate_lines(&[first, second.clone()], &[], &[]),
            Err(LotError::Lines(vec![Some(LineError::InvalidDate), None]))
        );
        // Without a mode, the first would make the line too.
        let mut first = line(1, "Lait", ReceptionMode::New);
        first.mode = None;
        first.quantity = "".into();
        assert_eq!(
            validate_lines(&[first, second], &[], &[]),
            Err(LotError::Lines(vec![
                Some(LineError::QuantityMustBePositive),
                None
            ]))
        );
    }

    #[test]
    fn a_line_in_error_makes_no_line_for_another_date_or_when_it_merges() {
        // Its date read, the first in error makes a line of that date only.
        let mut first = line(1, "Lait", ReceptionMode::New);
        first.quantity = "0".into();
        first.expires_on = "2026-11-12".into();
        let mut second = line(2, "Lait", ReceptionMode::Merge);
        second.expires_on = "2026-11-20".into();
        assert_eq!(
            validate_lines(&[first, second], &[], &[]),
            Err(LotError::Lines(vec![
                Some(LineError::QuantityMustBePositive),
                Some(LineError::NoStockToMerge)
            ]))
        );
        // A first that adds to a stock line makes none.
        let mut first = line(1, "Lait", ReceptionMode::Merge);
        first.quantity = "0".into();
        let second = line(2, "Lait", ReceptionMode::Merge);
        assert_eq!(
            validate_lines(&[first, second], &[], &[]),
            Err(LotError::Lines(vec![
                Some(LineError::QuantityMustBePositive),
                Some(LineError::NoStockToMerge)
            ]))
        );
    }

    #[test]
    fn every_line_in_error_is_reported() {
        let mut a = line(1, "Pain", ReceptionMode::New);
        a.quantity = "0".into();
        let b = line(2, "Riz", ReceptionMode::New);
        let mut c = line(3, "Sel", ReceptionMode::New);
        c.expires_on = "x".into();
        assert_eq!(
            validate_lines(&[a, b, c], &[], &[]),
            Err(LotError::Lines(vec![
                Some(LineError::QuantityMustBePositive),
                None,
                Some(LineError::InvalidDate),
            ]))
        );
    }

    #[test]
    fn nothing_left_to_receive_is_its_own_error() {
        let mut l = line(1, "Pain", ReceptionMode::New);
        l.excluded = true;
        assert_eq!(
            validate_lines(&[l], &[], &[]),
            Err(LotError::NothingToReceive)
        );
        assert_eq!(
            validate_lines(&[], &[], &[]),
            Err(LotError::NothingToReceive)
        );
    }

    #[test]
    fn a_line_without_a_mode_is_left_to_the_proposal() {
        let mut l = line(1, "Lait", ReceptionMode::Merge);
        l.mode = None;
        l.expires_on = "2026-11-20".into();
        let stock = [candidate(10, "Lait", "L", Some(date("2026-11-12")))];
        let lot = validate_lines(&[l], &stock, &[]).unwrap();
        assert_eq!(lot[0].mode, None);
    }

    // -- page_body ------------------------------------------------------------

    #[test]
    fn the_page_renders_one_fieldset_per_line_with_its_fields() {
        let mut lait = line(1, "Lait <bio>", ReceptionMode::Merge);
        lait.expires_on = "2026-11-12".into();
        let pain = line(2, "Pain", ReceptionMode::New);
        let html = page_body(&[lait, pain], &[None, None], "");
        assert!(
            html.contains(r#"<form method="post" action="/grocery-list/reception">"#),
            "{html}"
        );
        assert_eq!(
            html.matches("<fieldset class=\"card\">").count(),
            2,
            "{html}"
        );
        assert!(html.contains("<legend>Lait &lt;bio&gt;</legend>"), "{html}");
        let a = id(1);
        for field in [
            format!(r#"<input type="hidden" name="id.0" value="{a}"/>"#),
            r#"<input type="hidden" name="name.0" value="Lait &lt;bio&gt;"/>"#.to_string(),
            r#"<input type="number" name="quantity.0" step="any" value="2"/>"#
                .to_string(),
            r#"<input type="text" name="unit.0" value="L" placeholder="unité si vide (ex. kg, L)"/>"#
                .to_string(),
            r#"<input type="date" name="expires_on.0" value="2026-11-12" data-expiry-shortcuts/>"#
                .to_string(),
            r#"<input type="radio" name="mode.0" value="merge" checked/> Ajouter au stock existant (1 L)</label>"#
                .to_string(),
            r#"<input type="radio" name="mode.0" value="new"/> Nouvelle ligne de stock</label>"#
                .to_string(),
            r#"<input type="checkbox" name="exclude.0"/> Ne pas réceptionner</label>"#.to_string(),
        ] {
            assert!(html.contains(&field), "{field}\n{html}");
        }
        // A new proposal: no merge choice, the mode rides a hidden field.
        assert!(
            html.contains(r#"<input type="hidden" name="mode.1" value="new"/>"#),
            "{html}"
        );
        assert!(!html.contains(r#"name="mode.1" value="merge""#), "{html}");
        assert!(
            html.contains("<button type=\"submit\">Réceptionner</button>"),
            "{html}"
        );
        assert!(!html.contains("field-error"), "{html}");
    }

    #[test]
    fn a_line_in_error_shows_its_message_and_keeps_what_was_typed() {
        let mut lait = line(1, "Lait", ReceptionMode::New);
        lait.quantity = "abc".into();
        lait.unit = "bouteille".into();
        lait.expires_on = "2026-11-12".into();
        lait.merge_label = "Ajouter au stock existant (1 L)".into();
        let mut pain = line(2, "Pain", ReceptionMode::New);
        pain.excluded = true;
        let html = page_body(
            &[lait, pain],
            &[Some(LineError::QuantityMustBePositive), None],
            r#"<p class="notice error">x</p>"#,
        );
        assert!(html.contains(r#"<p class="notice error">x</p>"#), "{html}");
        assert_eq!(html.matches("field-error").count(), 1, "{html}");
        assert!(
            html.contains(&format!(
                r#"<p class="field-error">{}</p>"#,
                LineError::QuantityMustBePositive.text()
            )),
            "{html}"
        );
        assert!(
            html.contains(r#"name="quantity.0" step="any" value="abc""#),
            "{html}"
        );
        assert!(
            html.contains(r#"name="unit.0" value="bouteille""#),
            "{html}"
        );
        // The choice made is the one checked again.
        assert!(
            html.contains(r#"name="mode.0" value="new" checked/>"#),
            "{html}"
        );
        assert!(html.contains(r#"name="mode.0" value="merge"/>"#), "{html}");
        assert!(
            html.contains(r#"<input type="checkbox" name="exclude.1" checked/>"#),
            "{html}"
        );
    }

    #[test]
    fn every_error_has_its_words() {
        for e in [
            LineError::QuantityMustBePositive,
            LineError::QuantityTooLarge,
            LineError::InvalidDate,
            LineError::NoStockToMerge,
        ] {
            assert!(!e.text().is_empty(), "{e:?}");
        }
    }

    #[test]
    fn a_line_left_out_does_not_block_the_form() {
        // No browser check on the quantity: a line left out with its field
        // emptied still sends the form; the server checks the others.
        let html = page_body(&[line(1, "Pain", ReceptionMode::New)], &[], "");
        assert!(!html.contains("required"), "{html}");
        assert!(!html.contains("min="), "{html}");
    }

    #[test]
    fn nothing_to_merge_into_does_not_speak_only_of_the_date() {
        // Also met without a date: the unit changed, the line made above
        // left out.
        let text = LineError::NoStockToMerge.text();
        assert!(text.contains("unité"), "{text}");
        assert!(!text.contains("n'a cette date"), "{text}");
    }

    #[test]
    fn without_checked_items_the_page_says_so() {
        let html = page_body(&[], &[], "");
        assert!(html.contains("Aucun article coché"), "{html}");
        assert!(!html.contains("<form"), "{html}");
        assert!(html.contains(r#"href="/grocery-list""#), "{html}");
    }

    // -- banner ---------------------------------------------------------------

    #[test]
    fn each_refusal_of_the_lot_has_its_own_words() {
        let unavailable = banner("unavailable");
        for code in [
            "lines",
            "items_required",
            "not_found",
            "no_stock_to_merge",
            "quantity_too_large",
            "quantity_must_be_positive",
            "name_required",
            "duplicate_grocery_item",
            "forbidden",
        ] {
            assert_ne!(banner(code), unavailable, "{code}");
        }
    }

    // -- packs (#824) ---------------------------------------------------------

    #[test]
    fn a_line_rounded_in_packs_keeps_its_values_and_gets_a_hint() {
        use manage_our_home_shared::validation::stocks::{PackRounding, PackSize};
        let proposal = ReceptionLine {
            grocery_item_id: id(1),
            name: "Sucre en poudre".into(),
            quantity: 800.0,
            unit: "g".into(),
            expires_on: None,
            mode: ReceptionMode::Merge,
            stock_item: Some(stock_item(10, "Sucre en poudre", "kg", None)),
            pack: Some(PackRounding {
                count: 1,
                size: PackSize {
                    quantity: 1.0,
                    unit: "kg".into(),
                },
            }),
            item_type: None,
        };
        let l = form_line(&proposal);
        assert_eq!((l.quantity.as_str(), l.unit.as_str()), ("800", "g"));
        assert_eq!(l.pack_hint, "≈ 1 paquet de 1 kg");
        let html = page_body(&[l], &[None], "");
        for field in [
            r#"<input type="number" name="quantity.0" step="any" value="800" aria-describedby="hint.0"/>"#,
            r#"<p class="muted" id="hint.0">≈ 1 paquet de 1 kg</p>"#,
            r#"<input type="hidden" name="pack_hint.0" value="≈ 1 paquet de 1 kg"/>"#,
        ] {
            assert!(html.contains(field), "{field}\n{html}");
        }
        // The hint rides the form back.
        let back = parse_form(&pairs(&[
            ("id.0", &id(1).to_string()),
            ("pack_hint.0", "≈ 1 paquet de 1 kg"),
        ]));
        assert_eq!(back[0].pack_hint, "≈ 1 paquet de 1 kg");
    }

    #[test]
    fn a_line_without_packs_has_no_hint() {
        let html = page_body(&[line(1, "Lait", ReceptionMode::New)], &[None], "");
        assert!(!html.contains(r#"id="hint.0""#), "{html}");
        // The type's field (#1137) has its own description, the quantity none.
        assert!(!html.contains(r#"aria-describedby="hint.0""#), "{html}");
        assert!(
            html.contains(r#"<input type="number" name="quantity.0" step="any" value="2"/>"#),
            "{html}"
        );
    }

    #[test]
    fn a_merge_into_a_scanned_line_of_another_unit_of_its_kind_is_accepted() {
        // 800 g of sugar, scanned in kilograms: apps/api converts and merges.
        let mut l = line(1, "Sucre", ReceptionMode::Merge);
        l.quantity = "800".into();
        l.unit = "g".into();
        let scanned = [candidate(10, "Sucre", "kg", None)];
        let lot = validate_lines(&[l.clone()], &scanned, &scanned).unwrap();
        // Sent as typed: the conversion is apps/api's.
        assert_eq!(lot[0].quantity, Some(800.0));
        assert_eq!(lot[0].unit.as_deref(), Some("g"));
        // The same line in stock but not scanned: nothing to merge into.
        assert_eq!(
            validate_lines(&[l], &scanned, &[]),
            Err(LotError::Lines(vec![Some(LineError::NoStockToMerge)]))
        );
    }

    // -- the article's type (#1137) -------------------------------------------

    fn proposal_typed(mode: ReceptionMode, item_type: Option<ScannedType>) -> ReceptionLine {
        ReceptionLine {
            grocery_item_id: id(1),
            name: "Café".into(),
            quantity: 2.0,
            unit: "paquet".into(),
            expires_on: None,
            mode,
            stock_item: (mode == ReceptionMode::Merge)
                .then(|| stock_item(10, "Café", "paquet", None)),
            pack: None,
            item_type,
        }
    }

    fn scanned(tag: &str, label: &str, from_link: bool) -> Option<ScannedType> {
        Some(ScannedType {
            tag: tag.into(),
            label: label.into(),
            from_link,
            guess: None,
        })
    }

    /// The family's link for the name: pre-filled, and said so.
    #[test]
    fn the_name_s_link_is_prefilled_and_said_so() {
        let l = form_line(&proposal_typed(
            ReceptionMode::New,
            scanned("non-food", "Non alimentaire", true),
        ));
        assert_eq!(
            (l.type_label.as_str(), l.type_tag.as_str()),
            ("Non alimentaire", "non-food")
        );
        assert_eq!(
            (l.proposed.as_str(), l.proposed_label.as_str(), l.type_from),
            ("non-food", "Non alimentaire", TypeFrom::Link)
        );
        assert!(untouched(&l));
        assert_eq!(
            type_note(&l).as_deref(),
            Some("Le type que la famille a déjà donné à ce nom : vous pouvez le modifier.")
        );
    }

    /// The stock line's type, the article added to that line: without
    /// effect, as the maquette words it.
    #[test]
    fn the_stock_line_s_type_is_prefilled_without_effect_on_a_merge() {
        let l = form_line(&proposal_typed(
            ReceptionMode::Merge,
            scanned("en:coffees", "Cafés", false),
        ));
        assert_eq!(
            (l.type_label.as_str(), l.type_tag.as_str(), l.type_from),
            ("Cafés", "en:coffees", TypeFrom::Stock)
        );
        assert_eq!(
            type_note(&l).as_deref(),
            Some("Repris de la ligne de stock « Café » : sans effet si vous l'ajoutez à cette ligne.")
        );
        // The family's link, the article may merge: both said.
        let l = form_line(&proposal_typed(
            ReceptionMode::Merge,
            scanned("en:coffees", "Cafés", true),
        ));
        assert_eq!(
            type_note(&l).as_deref(),
            Some("Le type que la famille a déjà donné à ce nom : sans effet si vous l'ajoutez à la ligne existante, qui garde le sien.")
        );
    }

    /// No type proposed: an empty field, and a note only when the article
    /// may be added to an existing line.
    #[test]
    fn without_a_proposal_the_field_is_empty() {
        let l = form_line(&proposal_typed(ReceptionMode::New, None));
        assert_eq!((l.type_label.as_str(), l.type_tag.as_str()), ("", ""));
        assert_eq!(l.type_from, TypeFrom::None);
        assert!(!untouched(&l));
        assert_eq!(type_note(&l), None);
        let l = form_line(&proposal_typed(ReceptionMode::Merge, None));
        assert_eq!(
            type_note(&l).as_deref(),
            Some("Sans effet si vous ajoutez à la ligne existante : elle garde son type.")
        );
    }

    /// #1138: a type read from the article's name fills the field, says it
    /// is to be confirmed, and round-trips through the form.
    #[test]
    fn a_type_read_from_the_name_is_prefilled_to_be_confirmed() {
        let guessed = |guess| {
            Some(ScannedType {
                guess: Some(guess),
                ..scanned("non-food", "Non alimentaire", false).unwrap()
            })
        };
        let l = form_line(&proposal_typed(
            ReceptionMode::New,
            guessed(TypeGuess::NonFood),
        ));
        assert_eq!(
            (l.type_label.as_str(), l.type_tag.as_str(), l.type_from),
            (
                "Non alimentaire",
                "non-food",
                TypeFrom::Guess(TypeGuess::NonFood)
            )
        );
        assert!(untouched(&l));
        assert_eq!(
            type_note(&l).as_deref(),
            Some("Aucun type reconnu d'après le nom : « Non alimentaire » par défaut. Changez-le s'il s'agit d'un aliment.")
        );
        let l = form_line(&proposal_typed(
            ReceptionMode::Merge,
            guessed(TypeGuess::Suggestion),
        ));
        assert_eq!(
            type_note(&l).as_deref(),
            Some("Suggéré d'après une partie du nom : à confirmer, vous pouvez le modifier. Sans effet si vous l'ajoutez à la ligne existante, qui garde le sien. En nouvelle ligne, ce type devient aussi celui de la ligne existante, qui porte le même nom.")
        );
        for guess in [TypeGuess::Name, TypeGuess::Suggestion, TypeGuess::NonFood] {
            let from = TypeFrom::Guess(guess);
            assert_eq!(TypeFrom::read(from.code()), from);
        }
    }

    /// A type changed is no longer the one proposed: its source is no
    /// longer said, the merge's note still is.
    #[test]
    fn a_changed_type_drops_its_source_note() {
        let mut l = form_line(&proposal_typed(
            ReceptionMode::Merge,
            scanned("en:coffees", "Cafés", false),
        ));
        l.type_label = "Thés".into();
        l.type_tag = "en:teas".into();
        assert!(!untouched(&l));
        assert_eq!(
            type_note(&l).as_deref(),
            Some("Sans effet si vous ajoutez à la ligne existante : elle garde son type. En nouvelle ligne, ce type devient aussi celui de la ligne existante, qui porte le même nom.")
        );
        let mut l = form_line(&proposal_typed(
            ReceptionMode::New,
            scanned("en:coffees", "Cafés", true),
        ));
        l.type_label.clear();
        l.type_tag.clear();
        assert_eq!(type_note(&l), None);
    }

    /// The field drawn: the proposal in the datalist, or what the search
    /// found once in error.
    #[test]
    fn the_line_s_field_offers_the_proposal_or_what_was_found() {
        let l = form_line(&proposal_typed(
            ReceptionMode::New,
            scanned("en:coffees", "Cafés", true),
        ));
        let f = line_type_field(&l);
        assert_eq!((f.label.as_str(), f.tag.as_str()), ("Cafés", "en:coffees"));
        assert_eq!(
            f.suggestions,
            vec![Found {
                tag: "en:coffees".into(),
                label: "Cafés".into()
            }]
        );
        assert!(f.note.is_some());
        assert_eq!(f.error, None);
        let mut l = l;
        l.type_label = "Caf".into();
        let found = vec![Found {
            tag: "en:coffees".into(),
            label: "Cafés".into(),
        }];
        l.type_error = Some((TypeError::Unknown, found.clone()));
        let f = line_type_field(&l);
        assert_eq!(f.error, Some(TypeError::Unknown));
        assert_eq!(f.suggestions, found);
        let f = line_type_field(&form_line(&proposal_typed(ReceptionMode::New, None)));
        assert!(f.suggestions.is_empty());
    }

    #[test]
    fn the_type_fields_come_back_with_their_line() {
        let lines = parse_form(&pairs(&[
            ("id.0", &id(1).to_string()),
            ("item_type.0", "Cafés"),
            ("item_type_tag.0", "en:coffees"),
            ("proposed.0", "en:coffees"),
            ("proposed_label.0", "Cafés"),
            ("type_from.0", "stock"),
            ("id.1", &id(2).to_string()),
            ("type_from.1", "anything"),
        ]));
        assert_eq!(
            (
                lines[0].type_label.as_str(),
                lines[0].type_tag.as_str(),
                lines[0].proposed.as_str(),
                lines[0].proposed_label.as_str(),
                lines[0].type_from
            ),
            (
                "Cafés",
                "en:coffees",
                "en:coffees",
                "Cafés",
                TypeFrom::Stock
            )
        );
        assert_eq!(lines[1].type_from, TypeFrom::None);
        assert_eq!(lines[1].type_label, "");
    }

    /// The type read is sent with its line; an empty field, or a text no
    /// id stands for, sends none.
    #[test]
    fn the_type_read_is_sent_with_its_line() {
        let mut a = line(1, "Café", ReceptionMode::New);
        a.type_label = "Cafés".into();
        a.type_tag = "en:coffees".into();
        let mut b = line(2, "Pain", ReceptionMode::New);
        b.type_tag = "en:breads".into();
        let mut c = line(3, "Lessive", ReceptionMode::New);
        c.type_label = "Non alimentaire".into();
        c.type_tag = "non-food".into();
        let lot = validate_lines(&[a, b, c], &[], &[]).unwrap();
        let types: Vec<_> = lot.iter().map(|i| i.item_type.as_deref()).collect();
        assert_eq!(types, vec![Some("en:coffees"), None, Some("non-food")]);
    }

    /// A type in error stops its line, with its own words; the other lines
    /// are kept.
    #[test]
    fn a_type_in_error_stops_its_line_only() {
        let mut a = line(1, "Café", ReceptionMode::New);
        a.type_label = "Caf".into();
        a.type_error = Some((TypeError::Unknown, Vec::new()));
        let mut b = line(2, "Thé", ReceptionMode::New);
        b.type_label = "Thés".into();
        b.type_error = Some((TypeError::Unavailable, Vec::new()));
        let c = line(3, "Pain", ReceptionMode::New);
        assert_eq!(
            validate_lines(&[a, b, c], &[], &[]),
            Err(LotError::Lines(vec![
                Some(LineError::TypeUnknown),
                Some(LineError::TypeUnavailable),
                None
            ]))
        );
        // A line left out is not read.
        let mut a = line(1, "Café", ReceptionMode::New);
        a.type_error = Some((TypeError::Unknown, Vec::new()));
        a.excluded = true;
        let c = line(3, "Pain", ReceptionMode::New);
        assert!(validate_lines(&[a, c], &[], &[]).is_ok());
    }

    #[test]
    fn a_name_too_long_for_a_link_takes_no_type() {
        let mut a = line(1, &"é".repeat(201), ReceptionMode::New);
        assert!(validate_lines(&[a.clone()], &[], &[]).is_ok());
        a.type_label = "Cafés".into();
        a.type_tag = "en:coffees".into();
        assert_eq!(
            validate_lines(&[a.clone()], &[], &[]),
            Err(LotError::Lines(vec![Some(LineError::NameTooLongForType)]))
        );
        a.name = "é".repeat(200);
        assert!(validate_lines(&[a], &[], &[]).is_ok());
    }

    /// The field sits between the name and the quantity, numbered as its
    /// line, the proposal riding hidden fields; the script follows the form.
    #[test]
    fn each_line_draws_its_type_field() {
        let l = form_line(&proposal_typed(
            ReceptionMode::Merge,
            scanned("en:coffees", "Cafés", false),
        ));
        let html = page_body(&[l], &[None], "");
        let legend = html.find("<legend>Café</legend>").unwrap();
        let field = html
            .find(r#"<label for="item-type-0">Type d'article</label>"#)
            .unwrap();
        let quantity = html.find("Quantité").unwrap();
        assert!(legend < field && field < quantity, "{html}");
        for piece in [
            r#"<input type="text" id="item-type-0" name="item_type.0" value="Cafés""#,
            r#"<input type="hidden" name="item_type_tag.0" value="en:coffees"/>"#,
            r#"<input type="hidden" name="proposed.0" value="en:coffees"/>"#,
            r#"<input type="hidden" name="proposed_label.0" value="Cafés"/>"#,
            r#"<input type="hidden" name="type_from.0" value="stock"/>"#,
            "Repris de la ligne de stock « Café » : sans effet si vous l'ajoutez à cette ligne.",
            r#"data-unavailable="La recherche est indisponible. Réessayez, ou réceptionnez sans type"#,
            "/assets/type-picker-",
        ] {
            assert!(html.contains(piece), "{piece}\n{html}");
        }
        // Nothing checked: no form, no script.
        assert!(!page_body(&[], &[], "").contains("type-picker"));
    }

    #[test]
    fn a_type_in_error_is_said_on_its_line_and_its_field() {
        let mut l = line(1, "Café", ReceptionMode::New);
        l.type_label = "Caf".into();
        l.type_error = Some((TypeError::Unknown, Vec::new()));
        let html = page_body(&[l], &[Some(LineError::TypeUnknown)], "");
        assert!(html.contains(
            r#"<p class="field-error">Le type choisi n'existe pas : choisissez-en un dans la liste, ou videz le champ.</p>"#
        ), "{html}");
        assert!(html.contains(r#"aria-invalid="true""#), "{html}");
        assert!(html.contains(r#"name="item_type.0" value="Caf""#), "{html}");
    }

    #[test]
    fn a_type_refused_by_apps_api_has_its_words() {
        let unavailable = banner("unavailable");
        for code in [
            "unknown_tag",
            "name_too_long",
            "link_limit_reached",
            "name_required",
        ] {
            assert_ne!(banner(code), unavailable, "{code}");
        }
    }

    // -- #1156 ------------------------------------------------------------------

    /// The stock line's type is said to come from that line, by its own
    /// name — which may differ from the article's in its case — and that
    /// name round-trips through the form.
    #[test]
    fn the_stock_line_s_type_note_names_that_line() {
        let mut proposal =
            proposal_typed(ReceptionMode::Merge, scanned("en:coffees", "Cafés", false));
        proposal.stock_item = Some(stock_item(10, "CAFÉ moulu", "paquet", None));
        let l = form_line(&proposal);
        assert_eq!(l.stock_name, "CAFÉ moulu");
        assert_eq!(
            type_note(&l).as_deref(),
            Some("Repris de la ligne de stock « CAFÉ moulu » : sans effet si vous l'ajoutez à cette ligne.")
        );
        let html = page_body(&[l], &[None], "");
        assert!(
            html.contains(r#"<input type="hidden" name="stock_name.0" value="CAFÉ moulu"/>"#),
            "{html}"
        );
        let back = parse_form(&pairs(&[
            ("id.0", &id(1).to_string()),
            ("stock_name.0", "CAFÉ moulu"),
        ]));
        assert_eq!(back[0].stock_name, "CAFÉ moulu");
        // No stock line to merge into: none named.
        assert_eq!(
            form_line(&proposal_typed(ReceptionMode::New, None)).stock_name,
            ""
        );
    }

    /// The article may merge: a type that is not the existing line's own
    /// (read from the name, or changed) is said to become that line's too
    /// once received as a new line — the type goes to the name.
    #[test]
    fn a_type_received_as_a_new_line_is_said_to_reach_the_existing_one() {
        const TOO: &str = " En nouvelle ligne, ce type devient aussi celui de la ligne existante, qui porte le même nom.";
        let guessed = Some(ScannedType {
            guess: Some(TypeGuess::Suggestion),
            ..scanned("en:coffees", "Cafés", false).unwrap()
        });
        let l = form_line(&proposal_typed(ReceptionMode::Merge, guessed));
        assert_eq!(
            type_note(&l),
            Some(format!("Suggéré d'après une partie du nom : à confirmer, vous pouvez le modifier. Sans effet si vous l'ajoutez à la ligne existante, qui garde le sien.{TOO}"))
        );
        let mut l = form_line(&proposal_typed(
            ReceptionMode::Merge,
            scanned("en:coffees", "Cafés", false),
        ));
        l.type_label = "Thés".into();
        l.type_tag = "en:teas".into();
        assert_eq!(
            type_note(&l),
            Some(format!(
                "Sans effet si vous ajoutez à la ligne existante : elle garde son type.{TOO}"
            ))
        );
        // An empty field writes no type; the line's own type, or the
        // family's, is already the existing line's.
        l.type_label.clear();
        assert_eq!(
            type_note(&l).as_deref(),
            Some("Sans effet si vous ajoutez à la ligne existante : elle garde son type.")
        );
        for from_link in [false, true] {
            let l = form_line(&proposal_typed(
                ReceptionMode::Merge,
                scanned("en:coffees", "Cafés", from_link),
            ));
            assert!(!type_note(&l).unwrap().contains(TOO), "{from_link}");
        }
        // No existing line: nothing to say.
        let mut l = form_line(&proposal_typed(ReceptionMode::New, None));
        l.type_label = "Thés".into();
        assert_eq!(type_note(&l), None);
    }

    /// A name without a word (`***`) takes no type — apps/api would refuse
    /// its link, and the whole lot with it.
    #[test]
    fn a_name_without_a_word_takes_no_type() {
        let mut a = line(1, "*** ***", ReceptionMode::New);
        assert!(validate_lines(&[a.clone()], &[], &[]).is_ok());
        a.type_label = "Non alimentaire".into();
        a.type_tag = "non-food".into();
        assert_eq!(
            validate_lines(&[a], &[], &[]),
            Err(LotError::Lines(vec![Some(
                LineError::NameWithoutWordForType
            )]))
        );
    }

    fn typed_line(n: u128, label: &str, tag: &str) -> FormLine {
        FormLine {
            type_label: label.into(),
            type_tag: tag.into(),
            ..line(n, "Article", ReceptionMode::New)
        }
    }

    fn pastas() -> Vec<Found> {
        vec![Found {
            tag: "en:pastas".into(),
            label: "Pâtes".into(),
        }]
    }

    /// The texts to search: once each, on the lines received whose type is
    /// no longer the one proposed.
    #[test]
    fn the_types_to_search_are_those_changed_on_the_lines_received() {
        let proposed = form_line(&proposal_typed(
            ReceptionMode::New,
            scanned("en:coffees", "Cafés", true),
        ));
        let lines = [
            proposed,
            typed_line(2, "Pâtes", ""),
            typed_line(3, " PÂTES", ""),
            FormLine {
                excluded: true,
                ..typed_line(4, "Riz", "")
            },
            typed_line(5, "non alimentaire", ""),
            typed_line(6, "", "en:rices"),
        ];
        assert_eq!(type_searches(&lines), ["Pâtes"]);
    }

    /// Each type is read from the answers; one in error keeps no id.
    #[test]
    fn each_type_is_read_from_the_answers_and_one_in_error_keeps_no_id() {
        let mut answers = item_type::Answers::new();
        answers.insert("pâtes".into(), Some(pastas()));
        answers.insert("pâtes au blé".into(), Some(pastas()));
        answers.insert("riz".into(), None);
        let proposed = form_line(&proposal_typed(
            ReceptionMode::New,
            scanned("en:coffees", "Cafés", true),
        ));
        let mut lines = [
            proposed,
            typed_line(2, "Pâtes", ""),
            typed_line(3, "Pâtes au blé", "en:old"),
            typed_line(4, "Riz", "en:rices"),
            typed_line(5, "", "en:pastas"),
            FormLine {
                excluded: true,
                ..typed_line(6, "Pâtes au blé", "en:old")
            },
        ];
        apply_types(&mut lines, &answers);
        let got: Vec<(&str, Option<TypeError>)> = lines
            .iter()
            .map(|l| (l.type_tag.as_str(), l.type_error.as_ref().map(|(e, _)| *e)))
            .collect();
        assert_eq!(
            got,
            [
                ("en:coffees", None),
                ("en:pastas", None),
                ("", Some(TypeError::Unknown)),
                ("", Some(TypeError::Unavailable)),
                ("", None),
                ("en:old", None),
            ]
        );
        assert_eq!(lines[2].type_error, Some((TypeError::Unknown, pastas())));
    }

    /// apps/api refused a type that no longer exists (`unknown_tag`): every
    /// type sent is searched again, the one proposed included, and the
    /// lines whose type no search bears any more are pointed at.
    #[test]
    fn a_type_apps_api_no_longer_knows_is_pointed_at_on_its_line() {
        let proposed = |tag: &str, label: &str| {
            form_line(&proposal_typed(
                ReceptionMode::New,
                scanned(tag, label, true),
            ))
        };
        let mut lines = vec![
            proposed("en:gone-pastas", "Pâtes"),
            proposed("en:coffees", "Cafés"),
            typed_line(3, "Non alimentaire", "non-food"),
            typed_line(4, "", ""),
            FormLine {
                excluded: true,
                ..proposed("en:gone-pastas", "Pâtes")
            },
            proposed("en:rices", "Riz"),
            typed_line(7, &"r".repeat(200), "en:rices"),
        ];
        assert_eq!(sent_type_searches(&lines), ["Pâtes", "Cafés", "Riz"]);
        let mut answers = item_type::Answers::new();
        answers.insert("pâtes".into(), Some(pastas()));
        answers.insert(
            "cafés".into(),
            Some(vec![Found {
                tag: "en:coffees".into(),
                label: "Cafés".into(),
            }]),
        );
        // The search did not answer: the line is not pointed at.
        answers.insert("riz".into(), None);
        let errors = gone_types(&mut lines, &answers);
        assert_eq!(
            errors,
            [
                Some(LineError::TypeUnknown),
                None,
                None,
                None,
                None,
                None,
                None
            ]
        );
        assert_eq!(lines[0].type_tag, "");
        assert_eq!(lines[0].type_error, Some((TypeError::Unknown, pastas())));
        assert_eq!(lines[1].type_tag, "en:coffees");
        // Nothing found to point at: no line in error.
        let mut lines = vec![proposed("en:coffees", "Cafés")];
        assert_eq!(gone_types(&mut lines, &answers), [None]);
    }
}
