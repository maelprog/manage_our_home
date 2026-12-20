//! « Vérifier le ticket » (#1044): the lines of a till receipt apps/api
//! read (#1040), listed for review, each opened in place for correction,
//! then imported (`POST /groups/:id/receipts/:receipt_id/import`, #1041).
//!
//! The review is the answer to `POST /stocks/receipt` (apps/api keeps no
//! reading to fetch again): one form, posted to
//! `/stocks/receipt/{receipt_id}/import`, its fields numbered by line
//! (`name.0`, `quantity.0`…). Like the reception of the groceries, it
//! round-trips everything it shows — the label as printed, how sure the
//! recognition was, the category recognised, the wording of the merge
//! choice ride in hidden fields —
//! so that a line in error comes back as it was typed.
//!
//! Each line is a `<details>`: closed, its summary (name, category,
//! quantity, merge or new line, price); open, its fields. A line in error
//! comes back open. A box before it, ticked, takes it into the import.
//! « Ajouter une ligne manquante » adds one, by hand; with the script, a
//! touch on a line the ticket gave unread fills it (#1122). No JavaScript is
//! needed; `Script::ReceiptImport` counts again what will be imported as
//! the boxes and the prices change.
//!
//! Each line, and the line added by hand, carries the article's type
//! (#1136, `item_type::type_field_in`): the one apps/api proposes for it
//! (`proposal`) — the family's link for its name, else the category the
//! ticket's label was recognised as, a suggestion read in part of it, or
//! « Non alimentaire » when nothing is (#1138) — to be changed at will, a
//! note saying where it comes from. The import reads it (`resolve_types`) and sends it
//! with its line; apps/api writes it as the name's link.
//!
//! The lot is all or nothing on apps/api's side: the lines are checked here
//! first (`build_import`), then their merges against the family's stock
//! (`unmergeable`), so that the error shows on its line.

use std::collections::BTreeSet;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use chrono::NaiveDate;
use manage_our_home_shared::dto::budget::BudgetCategory;
use manage_our_home_shared::dto::groups::GroupMember;
use manage_our_home_shared::dto::receipts::{
    ReceiptAnalysis, ReceiptConfidence, ReceiptImportLine, ReceiptImportRequest,
    ReceiptImportResponse, ReceiptLine,
};
use manage_our_home_shared::dto::stocks::TypeGuess;
use manage_our_home_shared::validation::budget::{amount_to_cents, format_euros, EntryFormError};
use manage_our_home_shared::validation::stocks::{
    format_quantity, merge_target, normalize_unit, scanned_entry, ReceptionMode, StockCandidate,
    MAX_QUANTITY,
};
use uuid::Uuid;

use crate::app::{html_escape, shell_with_header, Width};
use crate::assets::Script;
use crate::icons::{icon, icon_link, Icon};
use crate::layout::CurrentUser;
use crate::routes::agenda::new::is_form_urlencoded;
use crate::routes::grocery_list::reception::stock_lines;
use crate::state::{api_request_auth, AppState};

use crate::routes::account::allergies::Found;

use super::fields::{expiry_field, merge_label, mode_choice};
use super::item_type::{self, guess_note, type_field_in, Propose, TypeError, TypeField};
use super::new::{combo_control, datalist, PLACES, PLACE_COMBO, UNITS, UNIT_COMBO};
use super::receipt::{budget_options, BudgetChoices, BudgetOptions};
use super::{family_context, fmt_date, fmt_num, stocks_cookie, FamilyContext};

/// One line of the review, as shown and as posted: every field is the text
/// of its input, parsed only by `validate_line`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ReviewLine {
    /// As the ticket printed it; empty for a line added by hand.
    pub label: String,
    pub confidence: ReceiptConfidence,
    pub name: String,
    /// The stock line's category: a place, `default_place` to begin with.
    pub category: String,
    /// The label of the type proposed (#1136), or, for
    /// [`TypeOrigin::Unmatched`], the category recognised that gives none:
    /// what the note under « Type d'article » quotes. Never sent.
    pub recognised: String,
    /// Where the type proposed comes from (#1136).
    pub origin: TypeOrigin,
    /// The id of the type proposed; empty when none is.
    pub proposed: String,
    /// « Type d'article »: its text, and the id the script or the proposal
    /// put beside it — once the import has read it (`resolve_types`), the
    /// id of the type it holds.
    pub type_label: String,
    pub type_tag: String,
    /// The field in error once read, and what the search found; set by the
    /// import, never posted.
    pub type_error: Option<(TypeError, Vec<Found>)>,
    pub quantity: String,
    pub unit: String,
    pub expires_on: String,
    /// `None` for a value that is neither `merge` nor `new`: apps/api then
    /// applies its proposal.
    pub mode: Option<ReceptionMode>,
    /// The wording of the « add to the existing stock » choice
    /// (`fields::merge_label`); empty when a new line is the only one.
    pub merge_label: String,
    /// In euros, as typed (`3,49`); empty for no price.
    pub price: String,
    /// The expense's budget category; `None`: « Sans catégorie ».
    pub budget_category: Option<Uuid>,
    /// The box before the line: ticked, the line is imported.
    pub included: bool,
}

/// The whole review: the ticket, its lines, the budget's choices.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Review {
    pub store: String,
    pub purchased_on: Option<NaiveDate>,
    pub total_cents: Option<i64>,
    /// The total less the sum of the lines read and of the discounts off
    /// the whole ticket, when they differ.
    pub total_mismatch: Option<i64>,
    /// The discounts off the whole ticket (`REMISE CARTE`), in cents,
    /// negative or 0: no line, taken off the expenses (#1103).
    pub ticket_discount_cents: i64,
    /// The lines of the ticket apps/api could not read whole, as printed:
    /// listed, never imported (#1103).
    pub unreadable: Vec<String>,
    /// Of `unreadable`, by index, those an article was added for by hand
    /// and sent with « Valider » (#1122): shown « Traitée ».
    pub unreadable_done: BTreeSet<usize>,
    pub to_budget: bool,
    /// `None`: « Personne ».
    pub paid_by: Option<Uuid>,
    pub lines: Vec<ReviewLine>,
}

/// Where the type a line proposes comes from (#1136), as apps/api gives it
/// (`ReceiptLine::item_type`, `unmatched_category`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum TypeOrigin {
    /// No type proposed: no category recognised, or a line added by hand.
    #[default]
    None,
    /// The category recognised on the ticket.
    Ticket,
    /// The family's link for the line's name.
    Link,
    /// A category recognised that the taxonomy names in no French.
    Unmatched,
    /// A suggestion read in part of the label, to be confirmed (#1138).
    Suggestion,
    /// Nothing recognised: « Non alimentaire » by default (#1138).
    NonFood,
}

impl TypeOrigin {
    fn code(self) -> &'static str {
        match self {
            TypeOrigin::None => "",
            TypeOrigin::Ticket => "ticket",
            TypeOrigin::Link => "link",
            TypeOrigin::Unmatched => "unmatched",
            TypeOrigin::Suggestion => "suggestion",
            TypeOrigin::NonFood => "non_food",
        }
    }

    fn read(v: &str) -> Self {
        match v {
            "ticket" => TypeOrigin::Ticket,
            "link" => TypeOrigin::Link,
            "unmatched" => TypeOrigin::Unmatched,
            "suggestion" => TypeOrigin::Suggestion,
            "non_food" => TypeOrigin::NonFood,
            _ => TypeOrigin::None,
        }
    }
}

/// The type a line of the ticket proposes (#1136): where it comes from,
/// its id and its label — for [`TypeOrigin::Unmatched`], no id, and the
/// category recognised.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Proposal {
    pub origin: TypeOrigin,
    pub tag: String,
    pub label: String,
}

pub(crate) fn proposal(line: &ReceiptLine) -> Proposal {
    match (&line.item_type, &line.unmatched_category) {
        (Some(t), _) => Proposal {
            origin: match (t.from_link, t.guess) {
                (true, _) => TypeOrigin::Link,
                (false, Some(TypeGuess::Suggestion)) => TypeOrigin::Suggestion,
                (false, Some(TypeGuess::NonFood)) => TypeOrigin::NonFood,
                (false, _) => TypeOrigin::Ticket,
            },
            tag: t.tag.clone(),
            label: t.label.clone(),
        },
        (None, Some(category)) => Proposal {
            origin: TypeOrigin::Unmatched,
            tag: String::new(),
            label: category.clone(),
        },
        (None, None) => Proposal::default(),
    }
}

/// Whether « Type d'article » still holds the type proposed, as proposed:
/// no search reads it again.
pub(crate) fn untouched(line: &ReviewLine) -> bool {
    matches!(
        line.origin,
        TypeOrigin::Ticket | TypeOrigin::Link | TypeOrigin::Suggestion | TypeOrigin::NonFood
    ) && !line.proposed.is_empty()
        && line.type_tag == line.proposed
        && line.type_label == line.recognised
}

/// The note under « Type d'article »: where the type proposed comes from,
/// while the field holds it; that the category recognised has no
/// equivalent, while it is empty.
pub(crate) fn type_note(line: &ReviewLine) -> Option<String> {
    match line.origin {
        TypeOrigin::Ticket if untouched(line) => Some(format!(
            "Proposé d'après la reconnaissance du ticket (« {} ») : vérifiez-le, vous pouvez le modifier.",
            line.recognised
        )),
        TypeOrigin::Link if untouched(line) => Some(
            "Le type que la famille a déjà donné à ce nom : vous pouvez le modifier.".to_string(),
        ),
        TypeOrigin::Suggestion | TypeOrigin::NonFood if untouched(line) => {
            let guess = if line.origin == TypeOrigin::Suggestion {
                TypeGuess::Suggestion
            } else {
                TypeGuess::NonFood
            };
            Some(guess_note(guess, "le libellé du ticket"))
        }
        TypeOrigin::Unmatched if line.type_label.trim().is_empty() => Some(format!(
            "La catégorie reconnue (« {} ») n'a pas d'équivalent : choisissez un type, ou laissez vide.",
            line.recognised
        )),
        _ => None,
    }
}

/// The « Type d'article » of a line, as `item_type::type_field_in` draws
/// it: the datalist offers the type proposed, or, in error, what the
/// search found.
pub(crate) fn line_type_field(line: &ReviewLine) -> TypeField {
    let suggestions = match (&line.type_error, line.proposed.is_empty()) {
        (Some((_, found)), _) => found.clone(),
        (None, false) => vec![Found {
            tag: line.proposed.clone(),
            label: line.recognised.clone(),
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

/// What the type picker says to do when its search does not answer, on
/// this page.
const UNAVAILABLE: &str =
    "La recherche est indisponible. Réessayez, ou importez sans type : vous pourrez le poser plus tard sur la fiche.";

/// The longest name a type takes: apps/api writes it as the name's link,
/// whose name is bound (`ingredient_links::LINK_NAME_MAX`, a test checks
/// they agree). Also the reception's (`grocery_list::reception`).
pub(crate) const LINK_NAME_MAX: usize = 200;

/// What stops a line from being imported as typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineError {
    NameRequired,
    QuantityMustBePositive,
    QuantityTooLarge,
    InvalidDate,
    /// Not a number, or below zero.
    PriceInvalid,
    PriceTooLarge,
    /// « Ajouter au stock existant » with no stock line left to add to: the
    /// name, the unit or the date changed since the proposal.
    NoStockToMerge,
    /// « Type d'article » holds no type (`ReviewLine::type_error`): the
    /// field says why.
    TypeInvalid,
    /// A name past the links' bound (apps/api's `LINK_NAME_MAX`) with a
    /// type: the link would not be written.
    NameTooLongForType,
    /// A name without a word (`***`, `item_type::holds_a_word`) with a
    /// type: apps/api would refuse its link (#1156).
    NameWithoutWordForType,
}

impl LineError {
    fn text(self) -> &'static str {
        match self {
            LineError::NameRequired => "Le nom est obligatoire.",
            LineError::QuantityMustBePositive => "La quantité doit être supérieure à zéro.",
            LineError::QuantityTooLarge => "La quantité ne peut pas dépasser 1 000 000 000.",
            LineError::InvalidDate => "La date de péremption n'est pas une date valide.",
            LineError::PriceInvalid => {
                "Le prix doit être un montant positif ou nul, par exemple 3,49."
            }
            LineError::PriceTooLarge => "Le prix dépasse le montant maximal d'une dépense.",
            LineError::NoStockToMerge => {
                "Aucune ligne de stock de ce nom et de cette unité ne peut recevoir cet article (vérifiez le nom, l'unité et la date de péremption) : choisissez sinon « Nouvelle ligne de stock »."
            }
            LineError::TypeInvalid => "Le type d'article n'est pas reconnu.",
            LineError::NameTooLongForType => {
                "Avec un type d'article, le nom ne peut pas dépasser 200 caractères."
            }
            LineError::NameWithoutWordForType => {
                "Avec un type d'article, le nom doit contenir au moins un mot : complétez-le, ou videz le type."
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
    NothingToImport,
}

/// A price in cents as the field shows it: `349` → `3,49`.
pub(crate) fn price_text(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let cents = cents.unsigned_abs();
    format!("{sign}{},{:02}", cents / 100, cents % 100)
}

/// A typed price, in cents: empty is no price; a comma or a point before
/// the cents; below zero or not a number is `PriceInvalid`, past the
/// budget's bound `PriceTooLarge` (`amount_to_cents`).
pub(crate) fn parse_price(s: &str) -> Result<Option<i64>, LineError> {
    let t = s.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let euros = t
        .replace(',', ".")
        .parse::<f64>()
        .map_err(|_| LineError::PriceInvalid)?;
    match amount_to_cents(euros) {
        Ok(cents) => Ok(Some(cents)),
        Err(EntryFormError::AmountTooLarge) => Err(LineError::PriceTooLarge),
        Err(_) => Err(LineError::PriceInvalid),
    }
}

/// What touching a line not read puts in « Ajouter une ligne manquante »
/// (#1122): its name, and the price for the budget, as typed (`2,35`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Prefill {
    pub name: String,
    pub price: String,
}

/// The `Prefill` of a line not read, as printed. The ticket's columns are runs of spaces: the words are kept, one space
/// between them. A last word that reads as a price — digits, a comma or a
/// point, two digits, a euro sign after it or not — is taken off the name
/// and becomes the price; anything else (a letter O for a zero, a discount
/// below zero, no cents) leaves the text whole and no price.
pub(crate) fn prefill(raw: &str) -> Prefill {
    let mut words: Vec<&str> = raw.split_whitespace().collect();
    if words.last() == Some(&"€") {
        words.pop();
    }
    let price = words.last().and_then(|w| {
        let w = w.strip_suffix('€').unwrap_or(w);
        let (euros, cents) = w.split_once([',', '.'])?;
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        (digits(euros) && digits(cents) && cents.len() == 2).then(|| format!("{euros},{cents}"))
    });
    match price {
        Some(price) => Prefill {
            name: words[..words.len() - 1].join(" "),
            price,
        },
        None => Prefill {
            name: raw.split_whitespace().collect::<Vec<_>>().join(" "),
            price: String::new(),
        },
    }
}

/// The place proposed for a line's stock category, to be changed at will:
/// the one of the stock line it adds to, when it has one; else, from the
/// Open Food Facts category recognised (`en:semi-skimmed-milks`), the
/// freezer for a frozen food, the fridge for a fresh one by its last word
/// (milks, yogurts, butters, cheeses, hams, fishes…) unless a word before makes it
/// a cupboard one (peanut butters, coconut milks), the cupboard otherwise;
/// nothing for an article not recognised. The Open Food Facts label itself
/// is no place: each would become a filter of /stocks.
pub(crate) fn default_place(line: &ReceiptLine) -> String {
    // Last words of a fresh food's category, plural `s` or `es` dropped.
    const FRESH: [&str; 16] = [
        "milk",
        "yogurt",
        "yoghurt",
        "cream",
        "butter",
        "cheese",
        "emmentaler",
        "comte",
        "mozzarella",
        "ham",
        "lardon",
        "steak",
        "breast",
        "salmon",
        "fish",
        "egg",
    ];
    // Words before that keep it in the cupboard.
    const SHELF: [&str; 6] = ["peanut", "coconut", "almond", "soy", "oat", "powdered"];
    let held = line
        .stock_item
        .as_ref()
        .and_then(|s| s.category.as_deref())
        .map(str::trim)
        .unwrap_or_default();
    if !held.is_empty() {
        return held.to_string();
    }
    let tag = line.category.as_deref().unwrap_or_default().trim();
    let tag = tag.split_once(':').map_or(tag, |(_, t)| t);
    if tag.is_empty() {
        return String::new();
    }
    let words: Vec<&str> = tag.split('-').collect();
    let place = if words.contains(&"frozen") {
        "Congélateur"
    } else {
        let (last, before) = words.split_last().unwrap_or((&"", &[]));
        // `cheeses` drops its `s`, `fishes` its `es`.
        let fresh = [Some(*last), last.strip_suffix('s'), last.strip_suffix("es")]
            .into_iter()
            .flatten()
            .any(|w| FRESH.contains(&w));
        if fresh && !before.iter().any(|w| SHELF.contains(w)) {
            "Frigo"
        } else {
            "Placard"
        }
    };
    place.to_string()
}

/// The review of a ticket just read: every line taken, its name, category,
/// quantity and unit as recognised, apps/api's merge proposal, its price;
/// the budget's choices of the import screen, its default category on
/// every line.
pub(crate) fn from_analysis(analysis: &ReceiptAnalysis, choices: &BudgetChoices) -> Review {
    let lines = analysis
        .lines
        .iter()
        .map(|l| (l, proposal(l)))
        .map(|(l, p)| ReviewLine {
            label: l.label.clone(),
            confidence: l.confidence,
            name: l.name.clone(),
            category: default_place(l),
            // The field holds the type proposed; empty when none is.
            type_label: if p.tag.is_empty() {
                String::new()
            } else {
                p.label.clone()
            },
            type_tag: p.tag.clone(),
            recognised: p.label,
            origin: p.origin,
            proposed: p.tag,
            type_error: None,
            quantity: fmt_num(l.quantity),
            unit: l.unit.clone(),
            expires_on: String::new(),
            mode: Some(l.mode),
            merge_label: merge_label(&l.name, l.mode, l.stock_item.as_ref()),
            price: price_text(l.price_cents),
            budget_category: choices.category,
            included: true,
        })
        .collect();
    Review {
        store: analysis.store.clone().unwrap_or_default(),
        purchased_on: analysis.purchased_on,
        total_cents: analysis.total_cents,
        total_mismatch: analysis.total_mismatch,
        ticket_discount_cents: analysis.ticket_discount_cents.min(0),
        unreadable: analysis.unreadable.clone(),
        unreadable_done: BTreeSet::new(),
        to_budget: choices.to_budget,
        paid_by: choices.paid_by,
        lines,
    }
}

fn confidence_code(c: ReceiptConfidence) -> &'static str {
    match c {
        ReceiptConfidence::Exact => "exact",
        ReceiptConfidence::Alias => "alias",
        ReceiptConfidence::Approximate => "approximate",
        ReceiptConfidence::Suggestion => "suggestion",
        ReceiptConfidence::None => "none",
    }
}

/// A posted confidence; anything else reads as sure, which shows nothing.
fn read_confidence(v: &str) -> ReceiptConfidence {
    match v {
        "alias" => ReceiptConfidence::Alias,
        "approximate" => ReceiptConfidence::Approximate,
        "suggestion" => ReceiptConfidence::Suggestion,
        "none" => ReceiptConfidence::None,
        _ => ReceiptConfidence::Exact,
    }
}

fn read_mode(v: Option<&str>) -> Option<ReceptionMode> {
    match v {
        Some("merge") => Some(ReceptionMode::Merge),
        Some("new") => Some(ReceptionMode::New),
        _ => None,
    }
}

fn read_id(v: Option<&str>) -> Option<Uuid> {
    v.and_then(|v| Uuid::parse_str(v.trim()).ok())
}

/// Reads the numbered fields back into the review, lines in their order. A
/// repeated field keeps its first occurrence. The line added by hand
/// (`name.new`…) comes last, when it has a name. A member who does not
/// reach the budget imports nothing to it, whatever was posted.
pub(crate) fn parse_review(pairs: &[(String, String)], reaches_budget: bool) -> Review {
    use std::collections::btree_map::{BTreeMap, Entry};
    // The page's own fields, then line index → field name → value; the
    // line added by hand under its own key.
    let mut page: BTreeMap<&str, &str> = BTreeMap::new();
    let mut fields: BTreeMap<usize, BTreeMap<&str, &str>> = BTreeMap::new();
    let mut added: BTreeMap<&str, &str> = BTreeMap::new();
    let mut unreadable = Vec::new();
    // The lines not read already added (#1122), by index.
    let mut done = BTreeSet::new();
    for (key, value) in pairs {
        // The lines not read: one field each, all of them, in order.
        if key == "unreadable" {
            unreadable.push(value.clone());
            continue;
        }
        if key == "unreadable_done" {
            done.extend(value.trim().parse::<usize>());
            continue;
        }
        let slot = match key.split_once('.') {
            None => page.entry(key.as_str()),
            Some((field, "new")) => added.entry(field),
            Some((field, index)) => match index.parse::<usize>() {
                Ok(index) => fields.entry(index).or_default().entry(field),
                Err(_) => continue,
            },
        };
        if let Entry::Vacant(slot) = slot {
            slot.insert(value);
        }
    }
    let text = |f: &BTreeMap<&str, &str>, name: &str| {
        f.get(name).map(|v| v.to_string()).unwrap_or_default()
    };
    let mut lines: Vec<ReviewLine> = fields
        .values()
        .map(|f| ReviewLine {
            label: text(f, "label"),
            confidence: read_confidence(f.get("confidence").copied().unwrap_or_default()),
            name: text(f, "name"),
            category: text(f, "category"),
            recognised: text(f, "recognised"),
            origin: TypeOrigin::read(f.get("origin").copied().unwrap_or_default()),
            proposed: text(f, "proposed"),
            type_label: text(f, "item_type"),
            type_tag: text(f, "item_type_tag"),
            type_error: None,
            quantity: text(f, "quantity"),
            unit: text(f, "unit"),
            expires_on: text(f, "expires_on"),
            mode: read_mode(f.get("mode").copied()),
            merge_label: text(f, "merge_label"),
            price: text(f, "price"),
            budget_category: read_id(f.get("budget_category").copied()),
            included: f.contains_key("include"),
        })
        .collect();
    let has_added = added.get("name").is_some_and(|n| !n.trim().is_empty());
    // The line not read the line added by hand was filled from: done once
    // sent with a name.
    if has_added {
        done.extend(
            page.get("unreadable_pick")
                .and_then(|v| v.trim().parse::<usize>().ok()),
        );
    }
    done.retain(|i| *i < unreadable.len());
    if has_added {
        lines.push(ReviewLine {
            label: String::new(),
            confidence: ReceiptConfidence::Exact,
            name: text(&added, "name"),
            category: text(&added, "category"),
            recognised: String::new(),
            origin: TypeOrigin::None,
            proposed: String::new(),
            type_label: text(&added, "item_type"),
            type_tag: text(&added, "item_type_tag"),
            type_error: None,
            quantity: text(&added, "quantity"),
            unit: text(&added, "unit"),
            expires_on: text(&added, "expires_on"),
            mode: Some(ReceptionMode::New),
            merge_label: String::new(),
            price: text(&added, "price"),
            budget_category: read_id(added.get("budget_category").copied()),
            included: true,
        });
    }
    Review {
        store: text(&page, "store"),
        purchased_on: page
            .get("purchased_on")
            .and_then(|d| d.trim().parse::<NaiveDate>().ok()),
        total_cents: page.get("total_cents").and_then(|v| v.trim().parse().ok()),
        total_mismatch: page
            .get("total_mismatch")
            .and_then(|v| v.trim().parse().ok()),
        ticket_discount_cents: page
            .get("ticket_discount_cents")
            .and_then(|v| v.trim().parse::<i64>().ok())
            .filter(|d| *d <= 0)
            .unwrap_or(0),
        unreadable,
        unreadable_done: done,
        to_budget: reaches_budget && page.contains_key("to_budget"),
        paid_by: if reaches_budget {
            read_id(page.get("paid_by").copied())
        } else {
            None
        },
        lines,
    }
}

/// One line checked the way apps/api will (`receipts::import::compose`),
/// in its order — the name, the quantity, the date, then, to the budget
/// only, the price — and composed into what is sent.
pub(crate) fn validate_line(
    line: &ReviewLine,
    to_budget: bool,
) -> Result<ReceiptImportLine, LineError> {
    let name = line.name.trim();
    if name.is_empty() {
        return Err(LineError::NameRequired);
    }
    // A text that does not read as a number is not above zero; `NaN` and
    // infinity read, and are refused as too large, as apps/api does.
    let quantity = match line.quantity.trim().replace(',', ".").parse::<f64>() {
        Ok(q) if q > 0.0 && q.is_finite() && q <= MAX_QUANTITY => q,
        Ok(q) if q > 0.0 || q.is_nan() => return Err(LineError::QuantityTooLarge),
        _ => return Err(LineError::QuantityMustBePositive),
    };
    let expires_on = match line.expires_on.trim() {
        "" => None,
        d => Some(d.parse::<NaiveDate>().map_err(|_| LineError::InvalidDate)?),
    };
    let (price_cents, budget_category_id) = if to_budget {
        (parse_price(&line.price)?, line.budget_category)
    } else {
        (None, None)
    };
    // The type last, as apps/api checks it: an empty field, or one whose
    // text no type stands for yet, sends none.
    if line.type_error.is_some() {
        return Err(LineError::TypeInvalid);
    }
    let item_type = match (line.type_label.trim(), line.type_tag.trim()) {
        ("", _) | (_, "") => None,
        (_, tag) => Some(tag.to_string()),
    };
    // In apps/api's order (`validate_link`): a word, then the bound.
    if item_type.is_some() && !item_type::holds_a_word(name) {
        return Err(LineError::NameWithoutWordForType);
    }
    if item_type.is_some() && name.chars().count() > LINK_NAME_MAX {
        return Err(LineError::NameTooLongForType);
    }
    let category = line.category.trim();
    Ok(ReceiptImportLine {
        name: name.to_string(),
        category: (!category.is_empty()).then(|| category.to_string()),
        quantity,
        unit: line.unit.trim().to_string(),
        mode: line.mode,
        expires_on,
        price_cents,
        budget_category_id,
        excluded: false,
        item_type,
    })
}

/// The import of the lines ticked, each checked (`validate_line`); the
/// lines left out are not sent. The ticket's discount goes with the budget
/// only.
pub(crate) fn build_import(review: &Review) -> Result<ReceiptImportRequest, LotError> {
    let mut errors = Vec::with_capacity(review.lines.len());
    let mut lines = Vec::new();
    for line in &review.lines {
        if !line.included {
            errors.push(None);
            continue;
        }
        match validate_line(line, review.to_budget) {
            Ok(sent) => {
                errors.push(None);
                lines.push(sent);
            }
            Err(e) => errors.push(Some(e)),
        }
    }
    if errors.iter().any(Option::is_some) {
        Err(LotError::Lines(errors))
    } else if lines.is_empty() {
        Err(LotError::NothingToImport)
    } else {
        Ok(ReceiptImportRequest {
            lines,
            to_budget: review.to_budget,
            paid_by: review.paid_by.filter(|_| review.to_budget),
            ticket_discount_cents: (review.to_budget && review.ticket_discount_cents != 0)
                .then_some(review.ticket_discount_cents),
        })
    }
}

/// The lines whose « Ajouter au stock existant » finds no stock line to add
/// to, by apps/api's rule (`stocks::reception::plan`, as the import applies
/// it): in the unit of a scanned stock line of the same name when its own
/// converts into it, among the family's stock (`stock`, the scanned ones
/// `scanned`) and the new lines the earlier lines of the ticket make.
/// `None` when every merge finds its line; else one entry per line of the
/// review. The lines ticked are taken as `build_import` sent them.
pub(crate) fn unmergeable(
    review: &Review,
    stock: &[StockCandidate<'_>],
    scanned: &[StockCandidate<'_>],
) -> Option<Vec<Option<LineError>>> {
    let sent: Vec<(usize, ReceiptImportLine)> = review
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.included)
        .filter_map(|(i, l)| validate_line(l, false).ok().map(|s| (i, s)))
        .collect();
    let units: Vec<String> = sent
        .iter()
        .map(|(_, s)| {
            let unit = normalize_unit(&s.unit);
            scanned_entry(&s.name, s.quantity, &unit, scanned)
                .map(|(_, u)| u)
                .unwrap_or(unit)
        })
        .collect();
    let mut candidates = stock.to_vec();
    let mut errors = vec![None; review.lines.len()];
    for ((i, s), unit) in sent.iter().zip(&units) {
        let target = merge_target(&s.name, unit, s.expires_on, &candidates);
        let new_line = match s.mode {
            Some(ReceptionMode::Merge) => false,
            Some(ReceptionMode::New) => true,
            None => target.is_none(),
        };
        if new_line {
            // A line of its own: one the lines after it may add to.
            candidates.push(StockCandidate {
                id: Uuid::nil(),
                name: &s.name,
                unit,
                expires_on: s.expires_on,
            });
        }
        if s.mode == Some(ReceptionMode::Merge) && target.is_none() {
            errors[*i] = Some(LineError::NoStockToMerge);
        }
    }
    errors.iter().any(Option::is_some).then_some(errors)
}

/// What the import will write, as the form stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Tally {
    pub articles: usize,
    /// Of the articles, those added to a stock line.
    pub merged: usize,
    /// Lines priced above zero, to the budget only, less those the
    /// ticket's discount takes to 0 (`expenses_left`).
    pub expenses: usize,
    /// What those lines cost, before the ticket's discount.
    pub spent_cents: i64,
    /// The ticket's discount, to the budget only, negative or 0: at most
    /// what is spent, as apps/api takes it off the expenses (#1103).
    pub discount_cents: i64,
}

pub(crate) fn tally(review: &Review) -> Tally {
    let mut t = Tally::default();
    let mut amounts = Vec::new();
    for line in review.lines.iter().filter(|l| l.included) {
        t.articles += 1;
        if line.mode == Some(ReceptionMode::Merge) {
            t.merged += 1;
        }
        if review.to_budget {
            if let Ok(Some(cents)) = parse_price(&line.price) {
                if cents > 0 {
                    amounts.push(cents);
                    t.spent_cents += cents;
                }
            }
        }
    }
    if review.to_budget {
        t.discount_cents = review.ticket_discount_cents.min(0).max(-t.spent_cents);
        t.expenses = expenses_left(&amounts, t.discount_cents);
    }
    t
}

/// How many of the expenses `amounts` (in cents, above 0) apps/api writes
/// once the ticket's discount is taken off them, as
/// `receipts::import::deduct` takes it: in proportion to their amounts,
/// the cents the division leaves to the largest remainders, the first of
/// equal ones first; an expense taken to 0 is not written.
pub(crate) fn expenses_left(amounts: &[i64], discount_cents: i64) -> usize {
    let amounts: Vec<i128> = amounts.iter().map(|a| i128::from(*a)).collect();
    let total: i128 = amounts.iter().sum();
    if total <= 0 || discount_cents >= 0 {
        return amounts.iter().filter(|a| **a > 0).count();
    }
    let off = i128::from(discount_cents).abs().min(total);
    let mut shares: Vec<(i128, i128)> = amounts
        .iter()
        .map(|a| (a * off / total, a * off % total))
        .collect();
    let left = off - shares.iter().map(|(s, _)| s).sum::<i128>();
    let mut order: Vec<usize> = (0..shares.len()).collect();
    order.sort_by(|a, b| shares[*b].1.cmp(&shares[*a].1));
    for &at in order.iter().take(left as usize) {
        shares[at].0 += 1;
    }
    amounts
        .iter()
        .zip(shares)
        .filter(|(a, (share, _))| **a - share > 0)
        .count()
}

/// The sentence under the lines, above « Valider ».
pub(crate) fn summary_text(tally: &Tally, to_budget: bool) -> String {
    let n = tally.articles;
    if n == 0 {
        return "Rien à importer.".to_string();
    }
    let s = |n: usize| if n > 1 { "s" } else { "" };
    let (m, f) = (tally.merged, n.saturating_sub(tally.merged));
    let stock = format!(
        "{n} article{} au stock ({m} ajouté{} à une ligne existante, {f} nouvelle{})",
        s(n),
        s(m),
        s(f)
    );
    if to_budget {
        let e = tally.expenses;
        let discount = match tally.discount_cents {
            0 => String::new(),
            d => format!(
                " (remise carte de {} déduite)",
                format_euros(d.unsigned_abs() as f64 / 100.0)
            ),
        };
        format!(
            "{stock} · {e} dépense{}, {}{discount}",
            s(e),
            format_euros((tally.spent_cents + tally.discount_cents) as f64 / 100.0)
        )
    } else {
        stock
    }
}

/// Where a successful import lands: the stocks, with what was written for
/// its notice (`list::receipt_notice`).
pub(crate) fn import_target(response: &ReceiptImportResponse) -> String {
    let added = response.lines.len();
    let merged = response
        .lines
        .iter()
        .filter(|l| l.mode == ReceptionMode::Merge)
        .count();
    let mut target = format!("/stocks?notice=receipt_imported&added={added}&merged={merged}");
    if response.kept {
        let expenses = response
            .lines
            .iter()
            .filter(|l| l.budget_entry.is_some())
            .count();
        target.push_str(&format!("&expenses={expenses}"));
    }
    target
}

/// The banner of an error of the whole lot, by apps/api's status and code,
/// or one found here (`lines`, `unavailable`). HTML: two
/// of them link back to the stocks.
pub(crate) fn banner(status: u16, code: &str) -> String {
    const BACK: &str = r#" <a href="/stocks">Retour aux stocks</a>"#;
    let (text, link) = match (status, code) {
        (_, "lines") => (
            "Certaines lignes ne peuvent pas être importées telles quelles : corrigez les lignes signalées.",
            "",
        ),
        (_, "lines_required") => (
            "Toutes les lignes sont exclues : il n'y a rien à importer.",
            "",
        ),
        (403, _) => (
            "Vous n'avez pas accès au budget : décochez « Importer aussi dans le budget », ou demandez l'accès à un administrateur. Rien n'a été ajouté au stock.",
            "",
        ),
        (409, "receipt_already_imported") => ("Ce ticket a déjà été importé.", BACK),
        (404, _) => (
            "Ce ticket, ou une catégorie du budget choisie, n'existe plus : rien n'a été importé.",
            BACK,
        ),
        (409, "no_stock_to_merge") => (
            "Un article ne peut plus être ajouté au stock existant : choisissez « Nouvelle ligne de stock » pour lui.",
            "",
        ),
        (400, "quantity_too_large") => (
            "Une quantité, ou le stock qu'elle complète, dépasserait 1 000 000 000.",
            "",
        ),
        (400, "paid_by_not_a_member") => (
            "Le payeur choisi n'est plus membre de la famille : choisissez-en un autre.",
            "",
        ),
        (409, "link_limit_reached") => (
            "La famille a enregistré le nombre maximal de types d'article : importez ces lignes sans type, ou retirez des types depuis la fiche des articles.",
            "",
        ),
        (400, "unknown_tag") => (
            "Un type d'article choisi n'existe plus : choisissez-en un autre, ou videz le champ.",
            "",
        ),
        (400, "too_many_lines") => (
            "Ce ticket a trop de lignes pour un seul import : laissez-en de côté, et ajoutez le reste ensuite.",
            "",
        ),
        (400, _) => (
            "Certaines lignes ne peuvent pas être importées telles quelles : vérifiez les noms, les quantités et les prix.",
            "",
        ),
        _ => (
            "Service momentanément indisponible, merci de réessayer. Vos corrections sont conservées sur cette page.",
            "",
        ),
    };
    format!(
        r#"<p class="notice error" role="alert">{}{link}</p>"#,
        html_escape(text)
    )
}

// -- the page -------------------------------------------------------------------

/// The ticket's store and date, over the title.
fn eyebrow(review: &Review) -> String {
    let mut parts = Vec::new();
    if let Some(date) = review.purchased_on {
        parts.push(format!("Ticket du {}", fmt_date(date)));
    }
    let store = review.store.trim();
    if !store.is_empty() {
        parts.push(html_escape(store));
    }
    if parts.is_empty() {
        "Ticket lu".to_string()
    } else {
        parts.join(" · ")
    }
}

/// The error of a line, under the field it is about.
fn error_after(error: Option<LineError>, i: usize, which: &[LineError]) -> String {
    match error {
        Some(e) if which.contains(&e) => format!(
            "\n<p class=\"field-error\" id=\"error-{i}\">{}</p>",
            html_escape(e.text())
        ),
        _ => String::new(),
    }
}

/// `aria-invalid` and the error's id on the field `which` names.
fn invalid(error: Option<LineError>, i: usize, which: &[LineError]) -> String {
    match error {
        Some(e) if which.contains(&e) => {
            format!(r#" aria-invalid="true" aria-describedby="error-{i}""#)
        }
        _ => String::new(),
    }
}

/// The budget category of one line, a `<select>`: « Sans catégorie », then
/// the family's.
fn budget_category_select(
    name: &str,
    categories: Option<&[BudgetCategory]>,
    selected: Option<Uuid>,
) -> String {
    let mut options = format!(
        r#"<option value=""{}>Sans catégorie</option>"#,
        if selected.is_none() { " selected" } else { "" }
    );
    for c in categories.unwrap_or_default() {
        options.push_str(&format!(
            r#"<option value="{id}"{on}>{label}</option>"#,
            id = c.id,
            on = if selected == Some(c.id) {
                " selected"
            } else {
                ""
            },
            label = html_escape(&c.name),
        ));
    }
    format!(r#"<label>Catégorie du budget<select name="{name}">{options}</select></label>"#)
}

/// One line: its box, then its `<details>`, the summary closed, the fields
/// open. A line in error comes back open, marked « À corriger ». Closed:
/// the name over the category and the entry, then the price, then the
/// quantity on the right (#1103).
fn line_item(
    i: usize,
    line: &ReviewLine,
    error: Option<LineError>,
    budget: Option<&BudgetOptions>,
) -> String {
    let warning = icon(Icon::Warning);
    let badge = match (error, line.confidence) {
        (Some(_), _) => r#" <span class="badge late">À corriger</span>"#.to_string(),
        (None, ReceiptConfidence::Approximate) => {
            format!(r#" <span class="badge soon">{warning} À vérifier</span>"#)
        }
        (None, ReceiptConfidence::Suggestion) => {
            format!(r#" <span class="badge soon">{warning} À confirmer</span>"#)
        }
        (None, ReceiptConfidence::None) => {
            format!(r#" <span class="badge late">{warning} Non reconnu</span>"#)
        }
        _ => String::new(),
    };
    let hint = match line.confidence {
        ReceiptConfidence::Approximate => "\n<p class=\"notice warning\">La catégorie est proposée avec un doute : confirmez-la ou changez-la.</p>",
        ReceiptConfidence::Suggestion => "\n<p class=\"notice warning\">Le type est suggéré d'après une partie des mots du libellé : confirmez-le ou changez-le.</p>",
        ReceiptConfidence::None => "\n<p class=\"notice warning\">Cet article n'a pas été reconnu : donnez-lui un nom et une catégorie.</p>",
        _ => "",
    };
    // What was recognised is said by the note under « Type d'article »
    // (#1136), no longer here.
    let read_as = if line.label.trim().is_empty() {
        String::new()
    } else {
        format!(
            "\n<p class=\"muted\">Lu sur le ticket : <code>{}</code></p>",
            html_escape(&line.label)
        )
    };
    let category = match line.category.trim() {
        "" => "Sans catégorie".to_string(),
        c => html_escape(c),
    };
    // Closed, the type follows the place (#1136), while it holds one.
    let item_type = match line.type_label.trim() {
        t if !t.is_empty() && line.type_error.is_none() => format!(" · {}", html_escape(t)),
        _ => String::new(),
    };
    // Both come back as posted on a 422, the unit as read too: escaped.
    let quantity = match line.quantity.trim().replace(',', ".").parse::<f64>() {
        Ok(q) if q.is_finite() => format_quantity(q, &line.unit),
        _ => format!("{} {}", line.quantity.trim(), line.unit.trim()),
    };
    let quantity = html_escape(&quantity);
    let entry = if line.mode == Some(ReceptionMode::Merge) {
        "Fusionne avec le stock existant"
    } else {
        "Nouvelle ligne"
    };
    let (amount, budget_fields) = match budget {
        Some(options) => {
            let amount = match parse_price(&line.price) {
                Ok(Some(cents)) => format!(
                    r#"<span class="amt" data-budget-only>{}</span>"#,
                    format_euros(cents as f64 / 100.0)
                ),
                _ => String::new(),
            };
            let price_errors = [LineError::PriceInvalid, LineError::PriceTooLarge];
            let fields = format!(
                r#"
<div class="pair" data-budget-only><label>Prix (€)<input type="text" inputmode="decimal" name="price.{i}" value="{price}"{invalid}/></label>{select}</div>{error}"#,
                price = html_escape(&line.price),
                invalid = invalid(error, i, &price_errors),
                select = budget_category_select(
                    &format!("budget_category.{i}"),
                    options.categories.as_deref(),
                    line.budget_category,
                ),
                error = error_after(error, i, &price_errors),
            );
            (amount, fields)
        }
        // The price still rides along, unseen, for the count.
        None => (
            String::new(),
            format!(
                r#"
<input type="hidden" name="price.{i}" value="{}"/>"#,
                html_escape(&line.price)
            ),
        ),
    };
    let name_errors = [LineError::NameRequired, LineError::NameTooLongForType];
    let quantity_errors = [
        LineError::QuantityMustBePositive,
        LineError::QuantityTooLarge,
    ];
    let date_errors = [LineError::InvalidDate];
    format!(
        r#"<li class="list-row rl">
<label class="field inline inc"><input type="checkbox" name="include.{i}" value="1"{included}/><span class="sr-only">Importer {name}</span></label>
<details{open}>
<summary><span class="what"><span><strong>{name}</strong>{badge}</span><span class="muted">{category}{item_type}</span><span class="muted">{entry}</span></span>{amount}<span class="qty">{quantity}</span>{expand}</summary>
<div class="rl-body">{read_as}{hint}
<input type="hidden" name="label.{i}" value="{label}"/>
<input type="hidden" name="confidence.{i}" value="{confidence}"/>
<input type="hidden" name="recognised.{i}" value="{recognised_value}"/>
<input type="hidden" name="origin.{i}" value="{origin}"/>
<input type="hidden" name="proposed.{i}" value="{proposed}"/>
<input type="hidden" name="merge_label.{i}" value="{merge_label}"/>
<label>Nom<input type="text" name="name.{i}" value="{name}"{name_invalid}/></label>{name_error}
{type_field}
{category_field}
<div class="pair"><label>Quantité<input type="number" step="any" name="quantity.{i}" value="{quantity_value}"{quantity_invalid}/></label>{unit_field}</div>{quantity_error}
{expiry}{date_error}
{mode}{merge_error}{budget_fields}
</div>
</details>
</li>
"#,
        included = if line.included { " checked" } else { "" },
        name = html_escape(&line.name),
        open = if error.is_some() { " open" } else { "" },
        expand = icon(Icon::Expand),
        label = html_escape(&line.label),
        confidence = confidence_code(line.confidence),
        recognised_value = html_escape(&line.recognised),
        origin = line.origin.code(),
        proposed = html_escape(&line.proposed),
        type_field = type_field_in(&line_type_field(line), &i.to_string(), UNAVAILABLE),
        merge_label = html_escape(&line.merge_label),
        name_invalid = invalid(error, i, &name_errors),
        name_error = error_after(error, i, &name_errors),
        category_field = combo_control(&PLACE_COMBO, &line.category, Some(i)),
        quantity_value = html_escape(&line.quantity),
        quantity_invalid = invalid(error, i, &quantity_errors),
        unit_field = combo_control(&UNIT_COMBO, &line.unit, Some(i)),
        quantity_error = error_after(error, i, &quantity_errors),
        expiry = expiry_field(i, &line.expires_on),
        date_error = error_after(error, i, &date_errors),
        mode = mode_choice(
            i,
            &line.merge_label,
            line.mode,
            &invalid(error, i, &[LineError::NoStockToMerge]),
        ),
        merge_error = error_after(error, i, &[LineError::NoStockToMerge]),
    )
}

/// The payer of the expenses, a `<select>`: « Personne », then the members.
fn payer_select(members: Option<&[GroupMember]>, selected: Option<Uuid>) -> String {
    let Some(members) = members else {
        return r#"<p class="muted">La liste des membres n'a pas pu être chargée : les dépenses seront sans payeur.</p>"#.to_string();
    };
    let mut options = format!(
        r#"<option value=""{}>Personne</option>"#,
        if selected.is_none() { " selected" } else { "" }
    );
    for m in members {
        options.push_str(&format!(
            r#"<option value="{id}"{on}>{name}</option>"#,
            id = m.user_id,
            on = if selected == Some(m.user_id) {
                " selected"
            } else {
                ""
            },
            name = html_escape(&m.display_name),
        ));
    }
    format!(r#"<label>Payé par<select name="paid_by">{options}</select></label>"#)
}

/// One line of the ticket not read (#1122), as printed. Without a script,
/// its text; `Script::ReceiptImport` shows instead the button that fills
/// « Ajouter une ligne manquante » from it (`prefill`), and the « − » that
/// takes that back. A line already added is « Traitée », and says so
/// through the form.
fn unread_row(i: usize, line: &str, done: bool) -> String {
    let text = html_escape(line);
    let traitee = format!("{} Traitée", icon(Icon::Check));
    if done {
        return format!(
            r#"<li class="ur-done"><span class="ur-text"><code>{text}</code></span><span class="badge ok">{traitee}</span><input type="hidden" name="unreadable_done" value="{i}"/></li>
"#
        );
    }
    let fill = prefill(line);
    format!(
        r#"<li data-ur="{i}"><span class="ur-text"><code>{text}</code></span><span class="badge ok" data-ur-done hidden>{traitee}</span><button type="button" class="ur-pick" hidden aria-label="Ajouter la ligne {text}" data-ur-pick data-name="{name}" data-price="{price}"><span class="ur-raw"><code>{text}</code></span><span class="badge soon" data-ur-pending hidden>En cours d'ajout</span><span class="ur-go">Ajouter {plus}</span></button><button type="button" class="secondary" hidden aria-label="Annuler l'ajout de {text}" data-ur-undo>{minus}</button></li>
"#,
        name = html_escape(&fill.name),
        price = html_escape(&fill.price),
        plus = icon(Icon::Plus),
        minus = icon(Icon::Minus),
    )
}

/// The page under the header. `budget`: what the budget's fields offer, for
/// a member who reaches it; `None` draws none of them.
pub(crate) fn page_body(
    receipt_id: Uuid,
    review: &Review,
    errors: &[Option<LineError>],
    banner: &str,
    budget: Option<&BudgetOptions>,
    group: Option<Uuid>,
) -> String {
    let count = review.lines.len();
    let discount = review.ticket_discount_cents;
    let mismatch = match (review.total_cents, review.total_mismatch) {
        (Some(total), Some(gap)) if gap != 0 => format!(
            r#"<p class="notice warning" role="status">Le total lu sur le ticket ({total}) diffère de la somme des lignes ({sum}{less}) : il manque peut-être un article, ou un prix est mal lu. Vérifiez les lignes ou ajoutez celle qui manque.</p>
"#,
            total = format_euros(total as f64 / 100.0),
            // The gap counts the ticket's discount (`REMISE CARTE`, no
            // line): `total - gap` is the lines' sum with it taken off.
            sum = format_euros(total.saturating_sub(gap) as f64 / 100.0),
            less = if discount != 0 {
                ", remise carte déduite"
            } else {
                ""
            },
        ),
        _ => String::new(),
    };
    // The lines of the ticket not read whole (#1103): told above the
    // lines, listed under them; never imported.
    let unread = review.unreadable.len();
    let (unread_notice, unread_count, unread_section) = if unread == 0 {
        (String::new(), String::new(), String::new())
    } else {
        let (verb, read, imported) = if unread > 1 {
            ("n'ont", "lues", "ne seront pas importées")
        } else {
            ("n'a", "lue", "ne sera pas importée")
        };
        let noun = if unread > 1 { "lignes" } else { "ligne" };
        let s = if unread > 1 { "s" } else { "" };
        let rows: String = review
            .unreadable
            .iter()
            .enumerate()
            .map(|(i, line)| unread_row(i, line, review.unreadable_done.contains(&i)))
            .collect();
        // The gap of the total, recalled where the lines that may explain
        // it are (#1122).
        let gap = match (review.total_cents, review.total_mismatch) {
            (Some(total), Some(gap)) if gap != 0 => format!(
                "\n<p class=\"muted\">Écart de total : le ticket indique {}, les lignes lues font {}{}. Ces lignes peuvent l'expliquer.</p>",
                format_euros(total as f64 / 100.0),
                format_euros(total.saturating_sub(gap) as f64 / 100.0),
                if discount != 0 {
                    ", remise carte déduite"
                } else {
                    ""
                },
            ),
            _ => String::new(),
        };
        (
            format!(
                r##"<p class="notice warning" role="status">{unread} {noun} du ticket {verb} pas pu être {read} en entier et {imported}. <a href="#lignes-non-reconnues">Voir les lignes non reconnues</a></p>
"##
            ),
            format!(", {unread} non reconnue{s}"),
            format!(
                r#"<section class="unread-lines" id="lignes-non-reconnues" aria-labelledby="ur-h"><h2 id="ur-h">{warning} Lignes non reconnues <span class="badge soon">{unread}</span></h2>
<p class="muted">Ces lignes du ticket n'ont pas pu être lues. <span data-ur-nojs>Elles ne seront pas importées : ajoutez celles que vous voulez ci-dessous.</span><span data-ur-js hidden>Touchez-en une pour l'ajouter à la main.</span></p>{gap}
<ul>
{rows}</ul>
<input type="hidden" name="unreadable_pick" value="" data-ur-index/>
<p class="sr-only" role="status" aria-live="polite" data-ur-status></p></section>
"#,
                warning = icon(Icon::Warning),
            ),
        )
    };
    // The ticket's discount, a row of the budget's (`data-budget-only`):
    // shown with the prices, taken off what is spent. An empty quantity
    // and a hidden chevron hold the lines' columns: its amount sits under
    // theirs.
    let discount_row = if budget.is_some() && discount != 0 {
        format!(
            r#"<li class="list-row rl-discount" data-budget-only><span class="rl-discount-sp" aria-hidden="true"></span><span class="what"><span><strong>Remise carte</strong> <span class="badge ok">Remise</span></span><span class="muted">Sur l'ensemble du ticket, déduite de la dépense · non rattachée à un article</span></span><span class="amt" data-discount>−{}</span><span class="qty" aria-hidden="true"></span>{}</li>
"#,
            format_euros(discount.unsigned_abs() as f64 / 100.0),
            icon(Icon::Expand)
        )
    } else {
        String::new()
    };
    let unreadable_fields: String = review
        .unreadable
        .iter()
        .map(|line| {
            format!(
                "<input type=\"hidden\" name=\"unreadable\" value=\"{}\"/>\n",
                html_escape(line)
            )
        })
        .collect();
    let lines: String = review
        .lines
        .iter()
        .enumerate()
        .map(|(i, l)| line_item(i, l, errors.get(i).copied().flatten(), budget))
        .collect();
    let added_price = if budget.is_some() {
        r#"<label data-budget-only>Prix (€)<input type="text" inputmode="decimal" name="price.new"/></label>"#
    } else {
        ""
    };
    let budget_block = match budget {
        Some(options) => {
            let when = match review.purchased_on {
                Some(d) => format!("datée du {}, jour du ticket", fmt_date(d)),
                None => "datée du jour, la date du ticket n'ayant pas été lue".to_string(),
            };
            format!(
                r#"<fieldset class="card"><legend>Budget</legend>
<label class="field inline"><input type="checkbox" name="to_budget" value="1" data-review-budget{checked}/> Importer aussi dans le budget</label>
{payer}
<p class="muted">Une dépense par article avec un prix, {when}. Le ticket sert de justificatif.</p>
</fieldset>
"#,
                checked = if review.to_budget { " checked" } else { "" },
                payer = payer_select(options.members.as_deref(), review.paid_by),
            )
        }
        None => String::new(),
    };
    let opt = |v: Option<String>| v.unwrap_or_default();
    let tally = tally(review);
    // Every line left out: said here, shown or hidden by the script as the
    // boxes change. No line at all (only lines not read) is no line left
    // out.
    let none = format!(
        r#"<p class="notice warning" role="status" data-review-none{}>Toutes les lignes sont exclues : il n'y a rien à importer.</p>
"#,
        if tally.articles == 0 && count > 0 {
            ""
        } else {
            " hidden"
        }
    );
    format!(
        r#"<section class="card sheet">
<div class="page-header"><hgroup><p class="eyebrow">{eyebrow}</p><h1>Vérifier le ticket</h1></hgroup>{close}</div>
{banner}{unread_notice}{mismatch}{none}<p class="muted">{count} {noun} lue{s}{unread_count}. Touchez une ligne pour la corriger ; décochez celles à laisser de côté.</p>
<form method="post" action="/stocks/receipt/{receipt_id}/import" data-receipt-review data-importing="Import en cours : stock puis budget…">
<input type="hidden" name="store" value="{store}"/>
<input type="hidden" name="purchased_on" value="{purchased_on}"/>
<input type="hidden" name="total_cents" value="{total_cents}"/>
<input type="hidden" name="total_mismatch" value="{total_mismatch}"/>
<input type="hidden" name="ticket_discount_cents" value="{discount}"/>
{unreadable_fields}<ul class="list">
{lines}{discount_row}</ul>
{unread_section}<details data-review-add><summary>{plus} Ajouter une ligne manquante</summary>
<div class="rl-body"><label>Nom<input type="text" name="name.new"/></label>
{added_type}
<div class="pair"><label>Quantité<input type="number" step="any" name="quantity.new" value="1"/></label><label>Unité<input type="text" name="unit.new" placeholder="unité si vide (ex. kg, L)" list="units"/></label></div>{added_price}</div>
</details>
{budget_block}<p class="muted" data-review-summary aria-live="polite">{summary}</p>
<p class="status sr-only" role="status" aria-live="polite" data-busy-status data-review-status></p>
<button type="submit" data-busy-label="Valider">Valider</button>
{units}{places}
</form>
</section>
{script}{types}"#,
        eyebrow = eyebrow(review),
        close = icon_link("btn secondary", "/stocks", "Fermer", Icon::Close),
        noun = if count > 1 { "lignes" } else { "ligne" },
        s = if count > 1 { "s" } else { "" },
        store = html_escape(&review.store),
        purchased_on = opt(review.purchased_on.map(|d| d.to_string())),
        total_cents = opt(review.total_cents.map(|v| v.to_string())),
        total_mismatch = opt(review.total_mismatch.map(|v| v.to_string())),
        plus = icon(Icon::Plus),
        summary = html_escape(&summary_text(&tally, review.to_budget)),
        units = datalist(UNIT_COMBO.list, &UNITS),
        places = datalist(PLACE_COMBO.list, &PLACES),
        script = Script::ReceiptImport.tag(),
        // The line added by hand proposes a type once its name is typed
        // (#1138).
        added_type = type_field_in(
            &TypeField {
                propose: group.map(|group| Propose {
                    group,
                    from: "name.new",
                }),
                ..TypeField::default()
            },
            "new",
            UNAVAILABLE
        ),
        types = Script::TypePicker.tag(),
    )
}

/// The texts « Type d'article » is searched for (#1156), once each
/// (`item_type::search_key`): on the lines ticked whose type is no longer
/// the one proposed, those that take a search (`item_type::needs_search`).
pub(crate) fn type_searches(review: &Review) -> Vec<String> {
    let mut keys = BTreeSet::new();
    review
        .lines
        .iter()
        .filter(|l| l.included && !untouched(l) && item_type::needs_search(&l.type_label))
        .map(|l| l.type_label.trim().to_string())
        .filter(|label| keys.insert(item_type::search_key(label)))
        .collect()
}

/// Reads « Type d'article » on each line ticked whose type is no longer
/// the one proposed, from the `answers` of [`type_searches`]
/// (`item_type::read_with`): `type_tag` then holds the type read, or, with
/// no id left, the line its `type_error` (#1156).
pub(crate) fn apply_types(review: &mut Review, answers: &item_type::Answers) {
    for line in review.lines.iter_mut().filter(|l| l.included) {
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

/// Reads « Type d'article » on each line ticked (#1136), as the article
/// forms read it (`item_type::choose`): a type left as proposed is taken
/// as it is; any other text is searched, once per text ([`type_searches`],
/// [`apply_types`]).
async fn resolve_types(state: &AppState, cookie: Option<&str>, review: &mut Review) {
    let mut answers = item_type::Answers::new();
    for label in type_searches(review) {
        let found = item_type::search(state, cookie, &label).await;
        answers.insert(item_type::search_key(&label), found);
    }
    apply_types(review, &answers);
}

/// The whole page.
pub(crate) fn page(
    fam: &FamilyContext,
    receipt_id: Uuid,
    review: &Review,
    errors: &[Option<LineError>],
    banner: &str,
    budget: Option<&BudgetOptions>,
) -> String {
    shell_with_header(
        Width::Form,
        "Vérifier le ticket",
        &fam.header,
        &page_body(receipt_id, review, errors, banner, budget, Some(fam.gid)),
    )
}

/// `POST /stocks/receipt/{receipt_id}/import`: the lines checked, then sent
/// to apps/api; imported, back to the stocks with what was written. A line
/// in error, or a lot apps/api refuses, shows the review again as typed.
pub async fn import(
    CurrentUser(me): CurrentUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(receipt_id): Path<Uuid>,
    raw_body: axum::body::Bytes,
) -> Response {
    if !is_form_urlencoded(&headers) {
        return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
    }
    let Some(fam) = family_context(&state, &headers, &me, "/stocks/receipt").await else {
        return Redirect::to("/groups/new").into_response();
    };
    let Ok(pairs) = serde_urlencoded::from_bytes::<Vec<(String, String)>>(&raw_body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let mut review = parse_review(&pairs, fam.reaches_budget);
    let cookie = stocks_cookie(&headers);
    resolve_types(&state, cookie.as_deref(), &mut review).await;
    let options = if fam.reaches_budget {
        Some(budget_options(&state, fam.gid, cookie.as_deref()).await)
    } else {
        None
    };
    let again = |status: StatusCode, errors: &[Option<LineError>], banner: String| {
        (
            status,
            Html(page(
                &fam,
                receipt_id,
                &review,
                errors,
                &banner,
                options.as_ref(),
            )),
        )
            .into_response()
    };
    let lot = match build_import(&review) {
        Ok(lot) => lot,
        Err(LotError::Lines(errors)) => {
            return again(
                StatusCode::UNPROCESSABLE_ENTITY,
                &errors,
                banner(422, "lines"),
            )
        }
        // Told by the page's own notice (`page_body`), not twice.
        Err(LotError::NothingToImport) => {
            return again(StatusCode::UNPROCESSABLE_ENTITY, &[], String::new())
        }
    };
    // A merge left without its stock line (a name, a unit or a date
    // changed) shown on its line, rather than by apps/api's 409 for the
    // whole lot. A stock that cannot be read leaves that to apps/api.
    if let Some(stock) = stock_lines(&state, fam.gid, cookie.as_deref()).await {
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
        if let Some(errors) = unmergeable(&review, &candidates, &scanned) {
            return again(
                StatusCode::UNPROCESSABLE_ENTITY,
                &errors,
                banner(422, "lines"),
            );
        }
    }
    let result = api_request_auth(
        &state,
        reqwest::Method::POST,
        &format!("/groups/{}/receipts/{receipt_id}/import", fam.gid),
        cookie.as_deref(),
        Some(serde_json::to_value(&lot).unwrap_or_default()),
    )
    .await;
    match result {
        Ok(resp) if resp.status == reqwest::StatusCode::OK => {
            // An answer that does not read leaves the counts out.
            let target = serde_json::from_value::<ReceiptImportResponse>(resp.body)
                .map(|r| import_target(&r))
                .unwrap_or_else(|_| "/stocks?notice=receipt_imported".to_string());
            Redirect::to(&target).into_response()
        }
        Ok(resp) if resp.status == reqwest::StatusCode::UNAUTHORIZED => {
            Redirect::to("/login").into_response()
        }
        Ok(resp) => {
            let status = if resp.status.is_server_error() {
                StatusCode::SERVICE_UNAVAILABLE
            } else {
                StatusCode::UNPROCESSABLE_ENTITY
            };
            let code = resp
                .body
                .get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("");
            again(status, &[], banner(resp.status.as_u16(), code))
        }
        Err(_) => again(
            StatusCode::SERVICE_UNAVAILABLE,
            &[],
            banner(503, "unavailable"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use manage_our_home_shared::dto::receipts::ImportedReceiptLine;
    use manage_our_home_shared::dto::stocks::ScannedType;
    use manage_our_home_shared::dto::stocks::StockItemResponse;
    use manage_our_home_shared::validation::stocks::ExpiryStatus;

    fn stock(name: &str, quantity: f64, unit: &str) -> StockItemResponse {
        StockItemResponse {
            id: Uuid::from_u128(77),
            group_id: Uuid::nil(),
            created_by: Uuid::nil(),
            name: name.into(),
            category: None,
            quantity,
            unit: unit.into(),
            reorder_threshold: None,
            low_stock: false,
            expires_on: None,
            expiry_status: ExpiryStatus::Unknown,
            barcode: None,
            planned_usage: None,
        }
    }

    fn read(
        name: &str,
        confidence: ReceiptConfidence,
        merge: Option<StockItemResponse>,
    ) -> ReceiptLine {
        ReceiptLine {
            label: name.to_uppercase(),
            name: name.into(),
            category: Some("en:milks".into()),
            category_label: Some("Laits".into()),
            confidence,
            quantity: 6.0,
            unit: "L".into(),
            price_cents: 714,
            mode: if merge.is_some() {
                ReceptionMode::Merge
            } else {
                ReceptionMode::New
            },
            stock_item: merge,
            item_type: Some(ScannedType {
                tag: "en:milks".into(),
                label: "Laits".into(),
                from_link: false,
                guess: None,
            }),
            unmatched_category: None,
        }
    }

    fn analysis(lines: Vec<ReceiptLine>) -> ReceiptAnalysis {
        ReceiptAnalysis {
            receipt_id: Uuid::from_u128(1044),
            store: Some("SUPER U".into()),
            purchased_on: NaiveDate::from_ymd_opt(2026, 11, 28),
            total_cents: Some(1500),
            total_mismatch: Some(72),
            unreadable_lines: 0,
            unreadable: Vec::new(),
            ticket_discount_cents: 0,
            lines,
        }
    }

    fn line(name: &str) -> ReviewLine {
        ReviewLine {
            label: name.to_uppercase(),
            confidence: ReceiptConfidence::Exact,
            name: name.into(),
            category: String::new(),
            recognised: String::new(),
            origin: TypeOrigin::None,
            proposed: String::new(),
            type_label: String::new(),
            type_tag: String::new(),
            type_error: None,
            quantity: "1".into(),
            unit: "L".into(),
            expires_on: String::new(),
            mode: Some(ReceptionMode::New),
            merge_label: String::new(),
            price: "2,50".into(),
            budget_category: None,
            included: true,
        }
    }

    fn review(lines: Vec<ReviewLine>, to_budget: bool) -> Review {
        Review {
            store: String::new(),
            purchased_on: None,
            total_cents: None,
            total_mismatch: None,
            ticket_discount_cents: 0,
            unreadable: Vec::new(),
            unreadable_done: BTreeSet::new(),
            to_budget,
            paid_by: None,
            lines,
        }
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    // -- prices ---------------------------------------------------------------

    #[test]
    fn a_price_is_written_in_euros_with_a_comma() {
        assert_eq!(price_text(349), "3,49");
        assert_eq!(price_text(5), "0,05");
        assert_eq!(price_text(1200), "12,00");
        assert_eq!(price_text(0), "0,00");
    }

    #[test]
    fn a_price_reads_with_a_comma_or_a_point_and_empty_is_none() {
        assert_eq!(parse_price("3,49"), Ok(Some(349)));
        assert_eq!(parse_price(" 3.49 "), Ok(Some(349)));
        assert_eq!(parse_price("2"), Ok(Some(200)));
        assert_eq!(parse_price("0"), Ok(Some(0)));
        assert_eq!(parse_price(""), Ok(None));
        assert_eq!(parse_price("   "), Ok(None));
    }

    #[test]
    fn a_negative_or_unreadable_price_is_refused_and_past_the_bound_too() {
        assert_eq!(parse_price("-0,30"), Err(LineError::PriceInvalid));
        assert_eq!(parse_price("trois"), Err(LineError::PriceInvalid));
        assert_eq!(parse_price("NaN"), Err(LineError::PriceInvalid));
        assert_eq!(parse_price("1e11"), Err(LineError::PriceTooLarge));
    }

    // -- the review of a ticket just read --------------------------------------

    #[test]
    fn a_ticket_read_gives_one_line_each_as_recognised() {
        let a = analysis(vec![
            read(
                "Lait <demi>",
                ReceiptConfidence::Exact,
                Some(stock("Lait", 6.0, "L")),
            ),
            read("Beurre", ReceiptConfidence::Approximate, None),
        ]);
        let cat = Uuid::from_u128(3);
        let me = Uuid::from_u128(9);
        let r = from_analysis(
            &a,
            &BudgetChoices {
                to_budget: true,
                category: Some(cat),
                paid_by: Some(me),
            },
        );
        assert_eq!(r.store, "SUPER U");
        assert_eq!(r.purchased_on, NaiveDate::from_ymd_opt(2026, 11, 28));
        assert_eq!(r.total_cents, Some(1500));
        assert_eq!(r.total_mismatch, Some(72));
        assert!(r.to_budget);
        assert_eq!(r.paid_by, Some(me));
        assert_eq!(r.lines.len(), 2);
        let first = &r.lines[0];
        assert_eq!(first.label, "LAIT <DEMI>");
        assert_eq!(first.name, "Lait <demi>");
        // A place proposed, not Open Food Facts' category; that one kept
        // as a hint, by its French name.
        assert_eq!(first.category, "Frigo");
        assert_eq!(first.recognised, "Laits");
        assert_eq!(first.quantity, "6");
        assert_eq!(first.unit, "L");
        assert_eq!(first.expires_on, "");
        assert_eq!(first.mode, Some(ReceptionMode::Merge));
        assert_eq!(first.merge_label, "Ajouter au stock existant (6 L)");
        assert_eq!(first.price, "7,14");
        assert_eq!(first.budget_category, Some(cat));
        assert!(first.included);
        assert_eq!(r.lines[1].confidence, ReceiptConfidence::Approximate);
        assert_eq!(r.lines[1].merge_label, "");
        assert_eq!(r.lines[1].mode, Some(ReceptionMode::New));
    }

    #[test]
    fn a_line_with_no_category_starts_empty() {
        let mut l = read("BIO PTT DEJ", ReceiptConfidence::None, None);
        l.category = None;
        l.category_label = None;
        l.item_type = None;
        let r = from_analysis(&analysis(vec![l]), &BudgetChoices::default());
        assert_eq!(r.lines[0].category, "");
        assert_eq!(r.lines[0].recognised, "");
        assert_eq!(r.lines[0].type_label, "");
        assert_eq!(r.lines[0].budget_category, None);
        assert!(!r.to_budget);
    }

    fn tagged(tag: Option<&str>) -> ReceiptLine {
        let mut l = read("Article", ReceiptConfidence::Exact, None);
        l.category = tag.map(str::to_string);
        l.category_label = tag.map(|_| "Libellé Open Food Facts".to_string());
        l
    }

    #[test]
    fn the_place_proposed_is_the_one_of_the_stock_line_merged_into() {
        let mut held = stock("Lait", 6.0, "L");
        held.category = Some("Cellier".into());
        let mut l = tagged(Some("en:semi-skimmed-milks"));
        l.stock_item = Some(held.clone());
        assert_eq!(default_place(&l), "Cellier");
        // A stock line with no place leaves the proposal to the category.
        held.category = Some("  ".into());
        l.stock_item = Some(held);
        assert_eq!(default_place(&l), "Frigo");
    }

    #[test]
    fn a_frozen_food_goes_to_the_freezer() {
        for tag in [
            "en:frozen-chips",
            "en:frozen-fish-fillets",
            "en:frozen-pizzas",
        ] {
            assert_eq!(default_place(&tagged(Some(tag))), "Congélateur", "{tag}");
        }
    }

    #[test]
    fn a_fresh_food_goes_to_the_fridge_by_its_last_word() {
        for tag in [
            "en:semi-skimmed-milks",
            "en:plain-yogurts",
            "en:fermented-creams",
            "en:unsalted-butters",
            "en:grated-emmentaler",
            "en:comte",
            "en:mozzarella",
            "en:goat-cheeses",
            "en:white-hams",
            "en:smoked-lardons",
            "en:ground-steaks",
            "en:chicken-breasts",
            "en:smoked-salmons",
            "en:fishes",
            "en:fatty-fishes",
            "en:farmed-fishes",
            "en:freshwater-fishes",
            "en:free-range-chicken-eggs",
        ] {
            assert_eq!(default_place(&tagged(Some(tag))), "Frigo", "{tag}");
        }
    }

    #[test]
    fn anything_else_recognised_goes_to_the_cupboard() {
        for tag in [
            "en:peanut-butters",
            "en:coconut-milks",
            "en:milk-chocolates",
            "en:basmati-rices",
            "en:ground-coffees",
            "en:orange-juices",
            "en:wheat-flour-type-55-for-bread",
        ] {
            assert_eq!(default_place(&tagged(Some(tag))), "Placard", "{tag:?}");
        }
    }

    #[test]
    fn an_article_not_recognised_has_no_place_proposed() {
        assert_eq!(default_place(&tagged(None)), "");
        assert_eq!(default_place(&tagged(Some(" "))), "");
    }

    // -- the numbered form ----------------------------------------------------

    #[test]
    fn the_numbered_fields_read_back_into_lines_in_order() {
        let cat = Uuid::from_u128(3).to_string();
        let me = Uuid::from_u128(9).to_string();
        let r = parse_review(
            &pairs(&[
                ("store", "SUPER U"),
                ("purchased_on", "2026-11-28"),
                ("total_cents", "1500"),
                ("total_mismatch", "72"),
                ("to_budget", "1"),
                ("paid_by", &me),
                ("label.1", "BEURRE DS"),
                ("confidence.1", "approximate"),
                ("name.1", "Beurre"),
                ("quantity.1", "1"),
                ("unit.1", ""),
                ("mode.1", "new"),
                ("price.1", "2,35"),
                ("budget_category.1", ""),
                ("include.0", "1"),
                ("label.0", "LAIT"),
                ("confidence.0", "exact"),
                ("name.0", "Lait"),
                ("name.0", "doublon"),
                ("category.0", "Frigo"),
                ("recognised.0", "Laits"),
                ("quantity.0", "6"),
                ("unit.0", "L"),
                ("expires_on.0", "2026-12-24"),
                ("mode.0", "merge"),
                ("merge_label.0", "Ajouter au stock existant (6 L)"),
                ("price.0", "7,14"),
                ("budget_category.0", &cat),
            ]),
            true,
        );
        assert_eq!(r.store, "SUPER U");
        assert_eq!(r.purchased_on, NaiveDate::from_ymd_opt(2026, 11, 28));
        assert_eq!(r.total_cents, Some(1500));
        assert_eq!(r.total_mismatch, Some(72));
        assert!(r.to_budget);
        assert_eq!(r.paid_by, Some(Uuid::from_u128(9)));
        assert_eq!(r.lines.len(), 2);
        let l = &r.lines[0];
        assert_eq!(l.name, "Lait", "the first occurrence is kept");
        assert_eq!(l.label, "LAIT");
        assert_eq!(l.confidence, ReceiptConfidence::Exact);
        assert_eq!(l.category, "Frigo");
        assert_eq!(l.recognised, "Laits");
        assert_eq!(l.quantity, "6");
        assert_eq!(l.expires_on, "2026-12-24");
        assert_eq!(l.mode, Some(ReceptionMode::Merge));
        assert_eq!(l.merge_label, "Ajouter au stock existant (6 L)");
        assert_eq!(l.price, "7,14");
        assert_eq!(l.budget_category, Some(Uuid::from_u128(3)));
        assert!(l.included);
        // No `include.1`: unticked, left out.
        assert!(!r.lines[1].included);
        assert_eq!(r.lines[1].confidence, ReceiptConfidence::Approximate);
        assert_eq!(r.lines[1].budget_category, None);
    }

    #[test]
    fn an_unknown_mode_or_confidence_is_read_safely() {
        let r = parse_review(
            &pairs(&[
                ("name.0", "Lait"),
                ("mode.0", "steal"),
                ("confidence.0", "sure"),
                ("paid_by", "not-a-uuid"),
                ("purchased_on", "hier"),
                ("total_cents", "beaucoup"),
            ]),
            true,
        );
        assert_eq!(r.lines[0].mode, None);
        assert_eq!(r.lines[0].confidence, ReceiptConfidence::Exact);
        assert_eq!(r.paid_by, None);
        assert_eq!(r.purchased_on, None);
        assert_eq!(r.total_cents, None);
        assert!(!r.to_budget);
    }

    #[test]
    fn the_line_added_by_hand_comes_last_when_it_has_a_name() {
        let r = parse_review(
            &pairs(&[
                ("name.0", "Lait"),
                ("include.0", "1"),
                ("name.new", "  Pain  "),
                ("quantity.new", "2"),
                ("unit.new", "baguette"),
                ("price.new", "1,90"),
            ]),
            true,
        );
        assert_eq!(r.lines.len(), 2);
        let added = &r.lines[1];
        assert_eq!(added.name, "  Pain  ");
        assert_eq!(added.label, "");
        assert_eq!(added.quantity, "2");
        assert_eq!(added.unit, "baguette");
        assert_eq!(added.price, "1,90");
        assert_eq!(added.mode, Some(ReceptionMode::New));
        assert_eq!(added.merge_label, "");
        assert!(added.included);
        // Without a name, nothing is added: its quantity defaults to 1.
        let r = parse_review(
            &pairs(&[("name.0", "Lait"), ("name.new", " "), ("quantity.new", "1")]),
            true,
        );
        assert_eq!(r.lines.len(), 1);
    }

    #[test]
    fn a_member_without_the_budget_imports_nothing_to_it() {
        let me = Uuid::from_u128(9).to_string();
        let r = parse_review(
            &pairs(&[("to_budget", "1"), ("paid_by", &me), ("name.0", "Lait")]),
            false,
        );
        assert!(!r.to_budget);
        assert_eq!(r.paid_by, None);
    }

    // -- one line ---------------------------------------------------------------

    #[test]
    fn a_line_is_composed_trimmed_with_its_choices() {
        let l = ReviewLine {
            name: "  Lait  ".into(),
            category: " Frigo ".into(),
            quantity: "1,5".into(),
            unit: " L ".into(),
            expires_on: "2026-12-24".into(),
            mode: Some(ReceptionMode::Merge),
            budget_category: Some(Uuid::from_u128(3)),
            ..line("Lait")
        };
        assert_eq!(
            validate_line(&l, true),
            Ok(ReceiptImportLine {
                name: "Lait".into(),
                category: Some("Frigo".into()),
                quantity: 1.5,
                unit: "L".into(),
                mode: Some(ReceptionMode::Merge),
                expires_on: NaiveDate::from_ymd_opt(2026, 12, 24),
                price_cents: Some(250),
                budget_category_id: Some(Uuid::from_u128(3)),
                excluded: false,
                item_type: None,
            })
        );
    }

    #[test]
    fn without_the_budget_neither_price_nor_category_is_read() {
        let l = ReviewLine {
            price: "pas un prix".into(),
            budget_category: Some(Uuid::from_u128(3)),
            category: "   ".into(),
            ..line("Lait")
        };
        let sent = validate_line(&l, false).unwrap();
        assert_eq!(sent.price_cents, None);
        assert_eq!(sent.budget_category_id, None);
        assert_eq!(sent.category, None);
    }

    #[test]
    fn each_field_has_its_error_in_apps_api_order() {
        let bad = |l: ReviewLine| validate_line(&l, true).unwrap_err();
        assert_eq!(
            bad(ReviewLine {
                name: "  ".into(),
                quantity: "0".into(),
                ..line("x")
            }),
            LineError::NameRequired
        );
        for q in ["0", "-1", "", "deux"] {
            assert_eq!(
                bad(ReviewLine {
                    quantity: q.into(),
                    ..line("Lait")
                }),
                LineError::QuantityMustBePositive,
                "{q}"
            );
        }
        assert_eq!(
            bad(ReviewLine {
                quantity: "1000000001".into(),
                ..line("Lait")
            }),
            LineError::QuantityTooLarge
        );
        assert!(validate_line(
            &ReviewLine {
                quantity: MAX_QUANTITY.to_string(),
                ..line("Lait")
            },
            true
        )
        .is_ok());
        assert_eq!(
            bad(ReviewLine {
                expires_on: "31/12/2026".into(),
                ..line("Lait")
            }),
            LineError::InvalidDate
        );
        assert_eq!(
            bad(ReviewLine {
                price: "-1".into(),
                ..line("Lait")
            }),
            LineError::PriceInvalid
        );
    }

    #[test]
    fn a_line_wrong_twice_gets_the_first_error_in_apps_api_order() {
        let bad = |l: ReviewLine| validate_line(&l, true).unwrap_err();
        // Name, quantity, date, price: each comes before the price.
        assert_eq!(
            bad(ReviewLine {
                name: "  ".into(),
                price: "-1".into(),
                ..line("x")
            }),
            LineError::NameRequired
        );
        assert_eq!(
            bad(ReviewLine {
                quantity: "0".into(),
                price: "-1".into(),
                ..line("Lait")
            }),
            LineError::QuantityMustBePositive
        );
        assert_eq!(
            bad(ReviewLine {
                expires_on: "31/12/2026".into(),
                price: "-1".into(),
                ..line("Lait")
            }),
            LineError::InvalidDate
        );
        // The quantity before the date.
        assert_eq!(
            bad(ReviewLine {
                quantity: "0".into(),
                expires_on: "31/12/2026".into(),
                ..line("Lait")
            }),
            LineError::QuantityMustBePositive
        );
    }

    // -- the lot ----------------------------------------------------------------

    #[test]
    fn the_lot_takes_the_lines_ticked_only() {
        let mut r = review(
            vec![
                line("Lait"),
                ReviewLine {
                    included: false,
                    quantity: "0".into(),
                    ..line("Sac")
                },
                line("Pain"),
            ],
            true,
        );
        r.paid_by = Some(Uuid::from_u128(9));
        let lot = build_import(&r).unwrap();
        assert!(lot.to_budget);
        assert_eq!(lot.paid_by, Some(Uuid::from_u128(9)));
        let names: Vec<&str> = lot.lines.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["Lait", "Pain"]);
    }

    #[test]
    fn without_the_budget_no_payer_is_sent() {
        let mut r = review(vec![line("Lait")], false);
        r.paid_by = Some(Uuid::from_u128(9));
        let lot = build_import(&r).unwrap();
        assert!(!lot.to_budget);
        assert_eq!(lot.paid_by, None);
    }

    #[test]
    fn the_lines_in_error_are_each_marked() {
        let r = review(
            vec![
                line("Lait"),
                ReviewLine {
                    quantity: "0".into(),
                    ..line("Oeufs")
                },
                ReviewLine {
                    included: false,
                    name: String::new(),
                    ..line("Sac")
                },
                ReviewLine {
                    name: " ".into(),
                    ..line("x")
                },
            ],
            false,
        );
        assert_eq!(
            build_import(&r),
            Err(LotError::Lines(vec![
                None,
                Some(LineError::QuantityMustBePositive),
                None,
                Some(LineError::NameRequired),
            ]))
        );
    }

    fn merging(name: &str, unit: &str) -> ReviewLine {
        ReviewLine {
            unit: unit.into(),
            mode: Some(ReceptionMode::Merge),
            ..line(name)
        }
    }

    fn held<'a>(name: &'a str, unit: &'a str, expires_on: Option<NaiveDate>) -> StockCandidate<'a> {
        StockCandidate {
            id: Uuid::from_u128(77),
            name,
            unit,
            expires_on,
        }
    }

    #[test]
    fn a_merge_that_finds_its_stock_line_is_no_error() {
        let stock = [held("Lait", "L", None)];
        // Compared trimmed and lowercased, as apps/api does.
        let r = review(vec![merging(" lait ", "l"), line("Beurre")], false);
        assert_eq!(unmergeable(&r, &stock, &[]), None);
    }

    #[test]
    fn a_merge_whose_name_or_unit_changed_is_pointed_at_on_its_line() {
        let stock = [held("Lait", "L", None)];
        let r = review(
            vec![
                line("Beurre"),
                merging("Lait d'avoine", "L"),
                merging("Lait", "kg"),
                ReviewLine {
                    included: false,
                    ..merging("Autre", "L")
                },
            ],
            false,
        );
        assert_eq!(
            unmergeable(&r, &stock, &[]),
            Some(vec![
                None,
                Some(LineError::NoStockToMerge),
                Some(LineError::NoStockToMerge),
                None,
            ])
        );
    }

    #[test]
    fn a_merge_dated_unlike_its_stock_line_finds_nothing() {
        let day = NaiveDate::from_ymd_opt(2026, 12, 24);
        let stock = [held("Lait", "L", day)];
        let mut l = merging("Lait", "L");
        l.expires_on = "2026-12-31".into();
        let r = review(vec![l.clone()], false);
        assert_eq!(
            unmergeable(&r, &stock, &[]),
            Some(vec![Some(LineError::NoStockToMerge)])
        );
        l.expires_on = "2026-12-24".into();
        assert_eq!(unmergeable(&review(vec![l], false), &stock, &[]), None);
    }

    #[test]
    fn a_merge_into_a_line_made_above_holds_only_while_that_one_is_ticked() {
        let r = review(vec![line("Lait"), merging("Lait", "L")], false);
        assert_eq!(unmergeable(&r, &[], &[]), None);
        let mut r = r;
        r.lines[0].included = false;
        assert_eq!(
            unmergeable(&r, &[], &[]),
            Some(vec![None, Some(LineError::NoStockToMerge)])
        );
    }

    #[test]
    fn a_merge_is_weighed_in_the_unit_of_a_scanned_line_of_its_name() {
        let scanned = [held("Farine", "kg", None)];
        let r = review(vec![merging("Farine", "g")], false);
        assert_eq!(unmergeable(&r, &scanned, &scanned), None);
        // Not scanned: grams do not go into kilograms.
        assert_eq!(
            unmergeable(&r, &scanned, &[]),
            Some(vec![Some(LineError::NoStockToMerge)])
        );
    }

    #[test]
    fn a_lot_with_every_line_left_out_is_nothing_to_import() {
        let r = review(
            vec![ReviewLine {
                included: false,
                ..line("Lait")
            }],
            true,
        );
        assert_eq!(build_import(&r), Err(LotError::NothingToImport));
        assert_eq!(
            build_import(&review(Vec::new(), true)),
            Err(LotError::NothingToImport)
        );
    }

    // -- the count ----------------------------------------------------------------

    #[test]
    fn the_count_reads_the_lines_ticked_their_mode_and_their_price() {
        let r = review(
            vec![
                ReviewLine {
                    mode: Some(ReceptionMode::Merge),
                    ..line("Lait")
                },
                line("Pain"),
                ReviewLine {
                    price: "0".into(),
                    ..line("Sac offert")
                },
                ReviewLine {
                    price: String::new(),
                    ..line("Sans prix")
                },
                ReviewLine {
                    price: "abc".into(),
                    ..line("Prix illisible")
                },
                ReviewLine {
                    included: false,
                    ..line("Exclu")
                },
            ],
            true,
        );
        assert_eq!(
            tally(&r),
            Tally {
                articles: 5,
                merged: 1,
                expenses: 2,
                spent_cents: 500,
                discount_cents: 0,
            }
        );
        let r = Review {
            to_budget: false,
            ..r
        };
        assert_eq!(
            tally(&r),
            Tally {
                articles: 5,
                merged: 1,
                expenses: 0,
                spent_cents: 0,
                discount_cents: 0,
            }
        );
    }

    #[test]
    fn the_summary_says_what_goes_to_the_stock_then_the_budget() {
        let t = Tally {
            articles: 13,
            merged: 10,
            expenses: 13,
            spent_cents: 5976,
            discount_cents: 0,
        };
        assert_eq!(
            summary_text(&t, true),
            "13 articles au stock (10 ajoutés à une ligne existante, 3 nouvelles) · 13 dépenses, 59,76 €"
        );
        assert_eq!(
            summary_text(&t, false),
            "13 articles au stock (10 ajoutés à une ligne existante, 3 nouvelles)"
        );
        let one = Tally {
            articles: 1,
            merged: 0,
            expenses: 1,
            spent_cents: 189,
            discount_cents: 0,
        };
        assert_eq!(
            summary_text(&one, true),
            "1 article au stock (0 ajouté à une ligne existante, 1 nouvelle) · 1 dépense, 1,89 €"
        );
        assert_eq!(summary_text(&Tally::default(), true), "Rien à importer.");
    }

    // -- the page -------------------------------------------------------------

    fn fam() -> FamilyContext {
        FamilyContext {
            gid: Uuid::nil(),
            name: "Foyer".to_string(),
            role: "owner".to_string(),
            edit_min_role: "admin".to_string(),
            reaches_budget: true,
            header: String::new(),
        }
    }

    fn options() -> BudgetOptions {
        use manage_our_home_shared::dto::budget::BudgetCategory;
        let category: BudgetCategory = serde_json::from_value(serde_json::json!({
            "id": Uuid::from_u128(3),
            "group_id": Uuid::nil(),
            "name": "Courses <bio>",
            "color": "blue",
            "monthly_cap": null,
            "created_at": "2026-11-28T10:00:00Z",
            "updated_at": "2026-11-28T10:00:00Z",
        }))
        .unwrap();
        let member: GroupMember = serde_json::from_value(serde_json::json!({
            "user_id": Uuid::from_u128(9),
            "role": "owner",
            "display_name": "Camille",
            "email": "camille@example.test",
        }))
        .unwrap();
        BudgetOptions {
            categories: Some(vec![category]),
            members: Some(vec![member]),
        }
    }

    fn read_review() -> Review {
        from_analysis(
            &analysis(vec![
                read(
                    "Lait <demi>",
                    ReceiptConfidence::Exact,
                    Some(stock("Lait", 6.0, "L")),
                ),
                read("Beurre", ReceiptConfidence::Approximate, None),
                read("BIO PTT DEJ", ReceiptConfidence::None, None),
            ]),
            &BudgetChoices {
                to_budget: true,
                category: Some(Uuid::from_u128(3)),
                paid_by: Some(Uuid::from_u128(9)),
            },
        )
    }

    fn body(
        review: &Review,
        errors: &[Option<LineError>],
        budget: Option<&BudgetOptions>,
    ) -> String {
        page_body(Uuid::from_u128(1044), review, errors, "", budget, None)
    }

    #[test]
    fn the_review_is_one_form_a_line_each_closed_its_box_ticked() {
        let html = body(&read_review(), &[], Some(&options()));
        assert!(html.contains(&format!(
            r#"<form method="post" action="/stocks/receipt/{}/import" data-receipt-review"#,
            Uuid::from_u128(1044)
        )));
        assert!(html.contains("Ticket du 28/11/2026 · SUPER U"));
        assert!(html.contains("3 lignes lues. Touchez une ligne pour la corriger"));
        assert_eq!(html.matches(r#"<li class="list-row rl">"#).count(), 3);
        assert_eq!(html.matches("<details>").count(), 3, "three lines");
        assert_eq!(html.matches("<details data-review-add>").count(), 1);
        assert!(!html.contains("<details open>"));
        assert!(html.contains(
            r#"<input type="checkbox" name="include.0" value="1" checked/><span class="sr-only">Importer Lait &lt;demi&gt;</span>"#
        ));
        // Closed, the line says what it is; open, it is edited.
        assert!(html.contains("<strong>Lait &lt;demi&gt;</strong>"));
        assert!(html.contains(r#"<span class="muted">Frigo · Laits</span>"#));
        assert!(html.contains("Fusionne avec le stock existant"));
        // The price, then the quantity on the right, before the chevron.
        assert!(html.contains(
            r#"<span class="amt" data-budget-only>7,14 €</span><span class="qty">6 L</span><svg"#
        ));
        // What was recognised is the note under « Type d'article » (#1136).
        assert!(html.contains("Lu sur le ticket : <code>LAIT &lt;DEMI&gt;</code></p>"));
        assert!(!html.contains("reconnu comme"));
        assert!(html.contains(r#"<input type="hidden" name="recognised.0" value="Laits"/>"#));
        assert!(html
            .contains(r#"name="mode.0" value="merge" checked/> Ajouter au stock existant (6 L)"#));
        assert!(html.contains(
            r#"<input type="date" name="expires_on.1" value="" data-expiry-shortcuts/>"#
        ));
        assert!(html.contains(r#"name="price.0" value="7,14""#));
        assert!(html.contains(&format!(
            r#"<option value="{}" selected>Courses &lt;bio&gt;</option>"#,
            Uuid::from_u128(3)
        )));
        assert!(html.contains(&format!(
            r#"<option value="{}" selected>Camille</option>"#,
            Uuid::from_u128(9)
        )));
        assert!(html.contains(r#"name="to_budget" value="1" data-review-budget checked"#));
        assert!(html.contains(
            "3 articles au stock (1 ajouté à une ligne existante, 2 nouvelles) · 3 dépenses, 21,42 €"
        ));
        assert!(html.contains(&Script::ReceiptImport.tag()));
    }

    #[test]
    fn the_lists_are_written_once_and_every_id_once() {
        let mut review = read_review();
        let first = review.lines[0].clone();
        review.lines = (0..50).map(|_| first.clone()).collect();
        let html = body(&review, &[], Some(&options()));
        assert_eq!(html.matches(r#"<datalist id="units">"#).count(), 1);
        assert_eq!(html.matches(r#"<datalist id="places">"#).count(), 1);
        let mut ids: Vec<&str> = html
            .split(" id=\"")
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap())
            .collect();
        let all = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), all, "an id is written twice");
        assert!(html.contains(r#"id="item-unit-49" name="unit.49""#));
        assert!(html.contains(r#"aria-controls="places-list-49""#));
    }

    #[test]
    fn a_doubtful_or_unknown_line_is_flagged_in_words() {
        let html = body(&read_review(), &[], Some(&options()));
        assert!(html.contains(r#"<span class="badge soon">"#));
        assert!(html.contains("À vérifier</span>"));
        assert!(html.contains("La catégorie est proposée avec un doute"));
        assert!(html.contains(r#"<span class="badge late">"#));
        assert!(html.contains("Non reconnu</span>"));
        assert!(html.contains("Cet article n'a pas été reconnu"));
        assert!(html.contains(r#"<input type="hidden" name="confidence.2" value="none"/>"#));
    }

    #[test]
    fn a_suggested_line_is_flagged_to_confirm_and_keeps_its_confidence() {
        let mut review = read_review();
        review.lines[0].confidence = ReceiptConfidence::Suggestion;
        let html = body(&review, &[], Some(&options()));
        assert!(html.contains("À confirmer</span>"));
        assert!(html.contains("Le type est suggéré d'après une partie des mots du libellé"));
        assert!(html.contains(r#"<input type="hidden" name="confidence.0" value="suggestion"/>"#));
        let r = parse_review(
            &pairs(&[("name.0", "Lait"), ("confidence.0", "suggestion")]),
            true,
        );
        assert_eq!(r.lines[0].confidence, ReceiptConfidence::Suggestion);
    }

    #[test]
    fn a_line_in_error_comes_back_open_its_field_marked() {
        let mut review = read_review();
        review.lines[1].quantity = "0".into();
        let html = page_body(
            Uuid::nil(),
            &review,
            &[None, Some(LineError::QuantityMustBePositive), None],
            &banner(422, "lines"),
            Some(&options()),
            None,
        );
        assert_eq!(html.matches("<details open>").count(), 1);
        assert!(html.contains(r#"<span class="badge late">À corriger</span>"#));
        assert!(html.contains(
            r#"name="quantity.1" value="0" aria-invalid="true" aria-describedby="error-1"/>"#
        ));
        assert!(html.contains(
            r#"<p class="field-error" id="error-1">La quantité doit être supérieure à zéro.</p>"#
        ));
        assert!(html.contains("corrigez les lignes signalées"));
    }

    #[test]
    fn a_merge_with_no_stock_line_marks_its_radios_and_points_at_its_message() {
        let review = read_review();
        let html = body(
            &review,
            &[Some(LineError::NoStockToMerge), None, None],
            Some(&options()),
        );
        assert!(
            html.contains(
                r#"<div class="field" role="radiogroup" aria-label="Entrée en stock" aria-invalid="true" aria-describedby="error-0">"#
            ),
            "{html}"
        );
        assert!(html.contains(r#"<p class="field-error" id="error-0">Aucune ligne de stock"#));
        // The other lines' radios stay unmarked.
        assert_eq!(html.matches("aria-invalid").count(), 1, "{html}");
    }

    #[test]
    fn a_member_without_the_budget_sees_no_price_and_no_budget() {
        let mut review = read_review();
        review.to_budget = false;
        let html = body(&review, &[], None);
        assert!(!html.contains("to_budget"), "{html}");
        assert!(!html.contains("Catégorie du budget"));
        assert!(!html.contains("paid_by"));
        assert!(!html.contains("price.new"));
        assert!(!html.contains(r#"class="amt""#));
        assert!(html.contains(r#"<input type="hidden" name="price.0" value="7,14"/>"#));
        assert!(
            html.contains("3 articles au stock (1 ajouté à une ligne existante, 2 nouvelles)</p>")
        );
    }

    #[test]
    fn a_total_that_differs_from_the_lines_is_told() {
        let html = body(&read_review(), &[], Some(&options()));
        assert!(html.contains(
            "Le total lu sur le ticket (15,00 €) diffère de la somme des lignes (14,28 €) : il manque peut-être un article"
        ), "{html}");
        // The gap counts the ticket's discount: the sum it gives is the
        // lines' with the discount taken off, and says so (articles
        // 4,30 €, card discount -0,30 €, total 3,90 €).
        let mut review = read_review();
        review.total_cents = Some(390);
        review.total_mismatch = Some(-10);
        review.ticket_discount_cents = -30;
        let html = body(&review, &[], None);
        assert!(html.contains(
            "Le total lu sur le ticket (3,90 €) diffère de la somme des lignes (4,00 €, remise carte déduite)"
        ), "{html}");
        let mut review = read_review();
        review.total_mismatch = None;
        assert!(!body(&review, &[], None).contains("Le total lu"));
    }

    /// #1156: a gap of zero, as posted back, is no gap — neither above the
    /// lines nor by the lines not read.
    #[test]
    fn a_gap_of_zero_is_not_told() {
        let mut review = with_unread_and_discount();
        review.total_cents = Some(390);
        review.total_mismatch = Some(-10);
        let html = body(&review, &[], None);
        assert!(
            html.contains("Le total lu") && html.contains("Écart de total"),
            "{html}"
        );
        review.total_mismatch = Some(0);
        let html = body(&review, &[], None);
        assert!(!html.contains("Le total lu"), "{html}");
        assert!(!html.contains("Écart de total"), "{html}");
        let posted = parse_review(
            &pairs(&[("total_cents", "390"), ("total_mismatch", "0")]),
            true,
        );
        assert_eq!(posted.total_mismatch, Some(0));
    }

    /// #1156 (debt of #1138): the line added by hand proposes its type
    /// from the name typed in it, for the page's family; without one, it
    /// proposes none.
    #[test]
    fn the_line_added_by_hand_proposes_its_type_from_its_name() {
        let gid = Uuid::from_u128(77);
        let html = page_body(
            Uuid::from_u128(1044),
            &read_review(),
            &[],
            "",
            None,
            Some(gid),
        );
        assert!(html.contains(&format!(
            r#"data-propose="/stocks/types/proposal" data-propose-group="{gid}" data-propose-from="name.new""#
        )), "{html}");
        // Once: the lines read carry the type apps/api proposed.
        assert_eq!(html.matches("data-propose=").count(), 1);
        assert!(html.contains(r#"name="name.new""#));
        assert!(!body(&read_review(), &[], None).contains("data-propose"));
    }

    // -- the lines not read, the ticket's discount (#1103) -----------------------

    fn with_unread_and_discount() -> Review {
        let mut a = analysis(vec![
            read("Lait", ReceiptConfidence::Exact, None),
            read("Beurre", ReceiptConfidence::Exact, None),
        ]);
        a.unreadable = vec!["BAGUETTE TRADITION".into(), "FROMAGE <RAPE>".into()];
        a.unreadable_lines = 2;
        a.ticket_discount_cents = -240;
        from_analysis(
            &a,
            &BudgetChoices {
                to_budget: true,
                ..BudgetChoices::default()
            },
        )
    }

    #[test]
    fn a_ticket_read_keeps_its_lines_not_read_and_its_discount() {
        let r = with_unread_and_discount();
        assert_eq!(r.unreadable, ["BAGUETTE TRADITION", "FROMAGE <RAPE>"]);
        assert_eq!(r.ticket_discount_cents, -240);
    }

    #[test]
    fn the_discount_is_sent_to_the_budget_only() {
        let r = with_unread_and_discount();
        assert_eq!(build_import(&r).unwrap().ticket_discount_cents, Some(-240));
        let r = Review {
            to_budget: false,
            ..with_unread_and_discount()
        };
        assert_eq!(build_import(&r).unwrap().ticket_discount_cents, None);
        let r = Review {
            ticket_discount_cents: 0,
            ..with_unread_and_discount()
        };
        assert_eq!(build_import(&r).unwrap().ticket_discount_cents, None);
    }

    /// The expenses apps/api writes once the discount is taken off them
    /// (`receipts::import::deduct`): in proportion to their amounts, the
    /// cents left to the largest remainders, the first of equal ones first;
    /// one taken to 0 is not written.
    #[test]
    fn the_expenses_left_are_those_apps_api_writes() {
        // 0,01 € + 10,00 €, 9,99 € off: 0 + 998 floored, the last cent
        // to the larger remainder, the 0,01 €'s; it goes to 0.
        assert_eq!(expenses_left(&[1, 1000], -999), 1);
        // Every one keeps some (the shares of apps/api's own test).
        assert_eq!(expenses_left(&[594, 129, 1140, 320], -240), 4);
        // Equal remainders: the first ones take the cents.
        assert_eq!(expenses_left(&[1, 1, 1], -2), 1);
        assert_eq!(expenses_left(&[5, 5], -9), 1);
        // Products past 2^53 (receipt-import.js counts in BigInt).
        assert_eq!(expenses_left(&[99_999_999, 99_999_999, 3], -99_999_999), 3);
        assert_eq!(expenses_left(&[99_999_999, 1], -99_999_999), 1);
        // Past what is spent: none left.
        assert_eq!(expenses_left(&[100, 50], -1_000), 0);
        // No discount, or nothing to take it off.
        assert_eq!(expenses_left(&[189, 0], 0), 1);
        assert_eq!(expenses_left(&[], -50), 0);
    }

    /// The count says what apps/api writes: a line the discount takes to
    /// 0 is no expense.
    #[test]
    fn the_count_leaves_out_an_expense_the_discount_takes_to_zero() {
        let mut r = with_unread_and_discount();
        r.lines[0].price = "0,01".into();
        r.lines[1].price = "10,00".into();
        r.ticket_discount_cents = -999;
        let t = tally(&r);
        assert_eq!(
            (t.expenses, t.spent_cents, t.discount_cents),
            (1, 1001, -999)
        );
        assert!(summary_text(&t, true)
            .ends_with(" · 1 dépense, 0,02 € (remise carte de 9,99 € déduite)"));
    }

    /// The discount comes off what is spent, never below 0 (as apps/api
    /// takes it off the expenses); without the budget it is not counted.
    #[test]
    fn the_count_takes_the_discount_off_what_is_spent() {
        let r = with_unread_and_discount();
        let t = tally(&r);
        assert_eq!(
            t,
            Tally {
                articles: 2,
                merged: 0,
                expenses: 2,
                spent_cents: 1428,
                discount_cents: -240,
            }
        );
        assert_eq!(
            summary_text(&t, true),
            "2 articles au stock (0 ajouté à une ligne existante, 2 nouvelles) · 2 dépenses, 11,88 € (remise carte de 2,40 € déduite)"
        );
        assert_eq!(
            summary_text(&t, false),
            "2 articles au stock (0 ajouté à une ligne existante, 2 nouvelles)"
        );
        let mut r = with_unread_and_discount();
        r.ticket_discount_cents = -5_000;
        let t = tally(&r);
        assert_eq!((t.expenses, t.discount_cents), (0, -1428));
        assert_eq!(
            summary_text(&t, true),
            "2 articles au stock (0 ajouté à une ligne existante, 2 nouvelles) · 0 dépense, 0,00 € (remise carte de 14,28 € déduite)"
        );
        r.to_budget = false;
        assert_eq!(tally(&r).discount_cents, 0);
    }

    #[test]
    fn the_lines_not_read_are_told_above_and_listed_under_the_lines() {
        let html = body(&with_unread_and_discount(), &[], Some(&options()));
        assert!(html.contains(
            r##"<p class="notice warning" role="status">2 lignes du ticket n'ont pas pu être lues en entier et ne seront pas importées. <a href="#lignes-non-reconnues">Voir les lignes non reconnues</a></p>"##
        ), "{html}");
        assert!(html.contains("2 lignes lues, 2 non reconnues. Touchez une ligne"));
        assert!(html.contains(
            r#"<section class="unread-lines" id="lignes-non-reconnues" aria-labelledby="ur-h">"#
        ));
        assert_eq!(html.matches(r#"<span class="ur-text">"#).count(), 2);
        assert!(html.contains("<code>BAGUETTE TRADITION</code>"));
        assert!(html.contains("<code>FROMAGE &lt;RAPE&gt;</code>"));
        assert!(!html.contains("<RAPE>"));
        // After the lines, before the one to add.
        let at = |needle: &str| html.find(needle).unwrap();
        assert!(at("</ul>\n<section class=\"unread-lines\"") < at("Ajouter une ligne manquante"));
        // One line: in the singular.
        let mut review = with_unread_and_discount();
        review.unreadable.truncate(1);
        review.lines.truncate(1);
        let html = body(&review, &[], None);
        assert!(html
            .contains("1 ligne du ticket n'a pas pu être lue en entier et ne sera pas importée."));
        assert!(html.contains("1 ligne lue, 1 non reconnue. Touchez"));
        // None: neither the notice nor the section.
        let html = body(&read_review(), &[], Some(&options()));
        assert!(!html.contains("lignes-non-reconnues"));
        assert!(!html.contains("non reconnue"));
    }

    #[test]
    fn the_discount_is_a_row_of_the_budget_and_rides_in_a_hidden_field() {
        let html = body(&with_unread_and_discount(), &[], Some(&options()));
        assert!(
            html.contains(r#"<input type="hidden" name="ticket_discount_cents" value="-240"/>"#)
        );
        assert!(
            html.contains(r#"<li class="list-row rl-discount" data-budget-only>"#),
            "{html}"
        );
        assert!(html.contains("<strong>Remise carte</strong>"));
        // An empty quantity and the chevron, hidden, after it: the lines'
        // columns.
        assert!(html.contains(
            r#"<span class="amt" data-discount>−2,40 €</span><span class="qty" aria-hidden="true"></span><svg"#
        ));
        // Without the budget, no row, but the field still rides along.
        let html = body(&with_unread_and_discount(), &[], None);
        assert!(!html.contains("rl-discount"));
        assert!(html.contains(r#"name="ticket_discount_cents" value="-240""#));
        // No discount: no row.
        let html = body(&read_review(), &[], Some(&options()));
        assert!(!html.contains("rl-discount"));
    }

    /// Nothing read whole, some lines not read: the review shows them, with
    /// nothing to import and no « every line left out ».
    #[test]
    fn a_ticket_with_only_lines_not_read_is_reviewed() {
        let mut review = with_unread_and_discount();
        review.lines.clear();
        let html = body(&review, &[], Some(&options()));
        assert!(html.contains("0 ligne lue, 2 non reconnues."), "{html}");
        assert!(html.contains("data-review-none hidden>"), "{html}");
        assert!(html.contains(">Rien à importer.</p>"));
    }

    #[test]
    fn every_line_left_out_is_told_above_the_lines() {
        const NONE: &str = r#"<p class="notice warning" role="status" data-review-none"#;
        const TEXT: &str = "Toutes les lignes sont exclues : il n'y a rien à importer.</p>";
        // Some line ticked: the notice waits, hidden, for the script.
        let html = body(&read_review(), &[], Some(&options()));
        assert!(html.contains(&format!("{NONE} hidden>{TEXT}")), "{html}");
        // None: it shows, before the count of the lines read.
        let mut review = read_review();
        for l in &mut review.lines {
            l.included = false;
        }
        let html = body(&review, &[], Some(&options()));
        let notice = html.find(&format!("{NONE}>{TEXT}")).expect("shown");
        assert!(notice < html.find("3 lignes lues").unwrap());
        // « Valider » stays a button the form can send without a script.
        assert!(
            html.contains(r#"<button type="submit" data-busy-label="Valider">Valider</button>"#)
        );
    }

    #[test]
    fn the_store_is_escaped_over_the_title_and_in_its_hidden_field() {
        let mut review = read_review();
        review.store = "SUPER <U> & \"fils\"".into();
        let html = body(&review, &[], Some(&options()));
        assert!(html.contains(
            r#"<p class="eyebrow">Ticket du 28/11/2026 · SUPER &lt;U&gt; &amp; &quot;fils&quot;</p>"#
        ));
        assert!(html.contains(
            r#"<input type="hidden" name="store" value="SUPER &lt;U&gt; &amp; &quot;fils&quot;"/>"#
        ));
        assert!(!html.contains("<U>"), "{html}");
    }

    #[test]
    fn the_quantity_and_unit_are_escaped_in_the_line_summary() {
        let mut review = read_review();
        // A unit posted back, or read, with markup in it.
        review.lines[0].quantity = "1".into();
        review.lines[0].unit = "<b id=pwn>L</b>".into();
        // A quantity that is no number, shown as typed.
        review.lines[1].quantity = "<i id=q>x</i>".into();
        review.lines[1].unit = "kg & co".into();
        let html = body(&review, &[], Some(&options()));
        assert!(!html.contains("<b id=pwn>"), "{html}");
        assert!(!html.contains("<i id=q>"), "{html}");
        assert!(
            html.contains("1 &lt;b id=pwn&gt;L&lt;/b&gt;</span>"),
            "{html}"
        );
        assert!(
            html.contains("&lt;i id=q&gt;x&lt;/i&gt; kg &amp; co</span>"),
            "{html}"
        );
    }

    #[test]
    fn the_page_round_trips_the_ticket_and_its_lines() {
        let review = read_review();
        let html = body(&review, &[], Some(&options()));
        // Every field the page writes, read back as a browser posts it.
        let mut pairs = Vec::new();
        for input in html.split("<input ").skip(1) {
            let input = input.split('>').next().unwrap();
            let attr = |name: &str| {
                input
                    .split(&format!(" {name}=\""))
                    .nth(1)
                    .or_else(|| input.strip_prefix(&format!("{name}=\"")))
                    .map(|v| v.split('"').next().unwrap().to_string())
            };
            let (Some(name), value) = (attr("name"), attr("value")) else {
                continue;
            };
            let kind = attr("type").unwrap_or_default();
            if (kind == "checkbox" || kind == "radio") && !input.contains(" checked") {
                continue;
            }
            let value = value
                .unwrap_or_default()
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"")
                .replace("&amp;", "&");
            pairs.push((name, value));
        }
        for select in html.split("<select name=\"").skip(1) {
            let name = select.split('"').next().unwrap().to_string();
            let value = select
                .split("\" selected>")
                .next()
                .and_then(|s| s.rsplit("value=\"").next())
                .unwrap()
                .to_string();
            pairs.push((name, value));
        }
        let back = parse_review(&pairs, true);
        assert_eq!(back, review);
        // The lines not read and the discount too.
        let review = with_unread_and_discount();
        let html = body(&review, &[], Some(&options()));
        let mut pairs = Vec::new();
        for input in html.split("<input type=\"hidden\" ").skip(1) {
            let input = input.split('>').next().unwrap();
            let field = |name: &str| {
                input
                    .split(&format!("{name}=\""))
                    .nth(1)
                    .map(|v| v.split('"').next().unwrap().to_string())
            };
            if let (Some(name), Some(value)) = (field("name"), field("value")) {
                pairs.push((name, value.replace("&lt;", "<").replace("&gt;", ">")));
            }
        }
        let back = parse_review(&pairs, true);
        assert_eq!(back.unreadable, review.unreadable);
        assert_eq!(back.ticket_discount_cents, -240);
    }

    // -- the lines not read, added by hand (#1122) -------------------------

    fn filled(name: &str, price: &str) -> Prefill {
        Prefill {
            name: name.into(),
            price: price.into(),
        }
    }

    #[test]
    fn a_line_not_read_with_a_price_at_its_end_gives_the_name_and_the_price() {
        assert_eq!(prefill("PAIN DE MIE 2,35"), filled("PAIN DE MIE", "2,35"));
        // A point before the cents is written with a comma, as typed.
        assert_eq!(
            prefill("YAOURT NAT BIO X8 3.60"),
            filled("YAOURT NAT BIO X8", "3,60")
        );
        assert_eq!(
            prefill("Prix en baisse 6,02"),
            filled("Prix en baisse", "6,02")
        );
        // The ticket's columns are spaces: the name keeps one between words.
        assert_eq!(
            prefill("  CAFE    MOULU        12,89 "),
            filled("CAFE MOULU", "12,89")
        );
        // The euro sign after the price, against it or apart.
        assert_eq!(prefill("CAFE MOULU 2,89 €"), filled("CAFE MOULU", "2,89"));
        assert_eq!(prefill("CAFE MOULU 2,89€"), filled("CAFE MOULU", "2,89"));
        // A price alone leaves the name to type.
        assert_eq!(prefill("2,35"), filled("", "2,35"));
    }

    #[test]
    fn a_line_not_read_without_a_price_to_read_is_the_name_whole() {
        // A letter O for a zero: no price, the text kept as printed.
        assert_eq!(
            prefill("SALADE BATAVIA              1,1O"),
            filled("SALADE BATAVIA 1,1O", "")
        );
        assert_eq!(prefill("FROMAGE RAPE"), filled("FROMAGE RAPE", ""));
        // A discount is no price of an article.
        assert_eq!(
            prefill("REMISE FIDELITE -1,00"),
            filled("REMISE FIDELITE -1,00", "")
        );
        // No cents, three decimals, or glued to the name: no price.
        assert_eq!(prefill("LOT DE 3"), filled("LOT DE 3", ""));
        assert_eq!(prefill("FARINE 1,000"), filled("FARINE 1,000", ""));
        assert_eq!(prefill("FARINE1,05"), filled("FARINE1,05", ""));
        assert_eq!(prefill("   "), filled("", ""));
    }

    /// The lines not read an article was added for come back « Traitée »:
    /// those already marked, and the one being added once it has a name.
    #[test]
    fn the_lines_not_read_already_added_read_back() {
        let posted = |extra: &[(&str, &str)]| {
            let mut list = vec![
                ("unreadable", "BAGUETTE"),
                ("unreadable", "FROMAGE RAPE"),
                ("unreadable", "PAIN 2,35"),
                ("unreadable_done", "2"),
            ];
            list.extend_from_slice(extra);
            parse_review(&pairs(&list), true).unreadable_done
        };
        assert_eq!(
            posted(&[("unreadable_pick", "0"), ("name.new", "Baguette")]),
            BTreeSet::from([0, 2])
        );
        // No name: nothing added, the line touched is not done.
        assert_eq!(
            posted(&[("unreadable_pick", "0"), ("name.new", " ")]),
            BTreeSet::from([2])
        );
        // Empty, not a number, or past the lines: nothing.
        for pick in ["", "x", "3"] {
            assert_eq!(
                posted(&[("unreadable_pick", pick), ("name.new", "Baguette")]),
                BTreeSet::from([2]),
                "{pick}"
            );
        }
        assert_eq!(posted(&[("unreadable_done", "9")]), BTreeSet::from([2]));
    }

    #[test]
    fn each_line_not_read_is_a_button_that_fills_the_line_to_add() {
        let mut review = with_unread_and_discount();
        review.unreadable = vec!["PAIN DE MIE 2,35".into(), "FROMAGE <RAPE>".into()];
        let html = body(&review, &[], Some(&options()));
        // The heading counts them; the gap of the total is recalled.
        assert!(
            html.contains(r#"<h2 id="ur-h"><svg class="icon""#),
            "{html}"
        );
        assert!(
            html.contains(r#"Lignes non reconnues <span class="badge soon">2</span></h2>"#),
            "{html}"
        );
        assert!(html.contains(
            "<p class=\"muted\">Écart de total : le ticket indique 15,00 €, les lignes lues font 14,28 €, remise carte déduite. Ces lignes peuvent l'expliquer.</p>"
        ), "{html}");
        // Without a script, the text alone; the script shows the buttons.
        assert!(html.contains(r#"<span class="ur-text"><code>PAIN DE MIE 2,35</code></span>"#));
        assert!(html.contains(
            r#"<button type="button" class="ur-pick" hidden aria-label="Ajouter la ligne PAIN DE MIE 2,35" data-ur-pick data-name="PAIN DE MIE" data-price="2,35">"#
        ), "{html}");
        assert!(html.contains(
            r#"<button type="button" class="secondary" hidden aria-label="Annuler l'ajout de PAIN DE MIE 2,35" data-ur-undo>"#
        ), "{html}");
        // Escaped, in the text as in the attributes.
        assert!(html.contains(r#"data-name="FROMAGE &lt;RAPE&gt;" data-price="">"#));
        assert!(!html.contains("<RAPE>"));
        assert_eq!(html.matches("data-ur-pick ").count(), 2);
        // The line being added, by its index; « Ajouter une ligne
        // manquante » found by the script; a status of its own.
        assert!(html
            .contains(r#"<input type="hidden" name="unreadable_pick" value="" data-ur-index/>"#));
        assert!(html.contains("<details data-review-add>"), "{html}");
        assert!(html.contains(
            r#"<p class="sr-only" role="status" aria-live="polite" data-ur-status></p>"#
        ));
        // After the lines read, before the line to add.
        let at = |needle: &str| html.find(needle).unwrap();
        assert!(at("<section class=\"unread-lines\"") < at("Ajouter une ligne manquante"));
        assert!(at("</ul>\n<section class=\"unread-lines\"") > 0);
        // Every hook the script reads.
        let script = super::super::receipt::IMPORT_SCRIPT;
        for hook in [
            "data-review-add",
            "data-ur-index",
            "data-ur-status",
            "data-ur-pick",
            "data-ur-undo",
            "data-ur-pending",
            "data-ur-done",
            "data-ur-js",
            "data-ur-nojs",
            "li[data-ur]",
            "ur-text",
            "ur-go",
            "ur-done",
        ] {
            let in_page = hook.strip_prefix("li[").map_or(hook.to_string(), |h| {
                format!("<li {}=", h.trim_end_matches(']'))
            });
            assert!(html.contains(&in_page), "{hook} not in the page");
            assert!(script.contains(hook), "{hook} not read by the script");
        }
        // No gap: no word of it.
        review.total_mismatch = None;
        let html = body(&review, &[], Some(&options()));
        assert!(!html.contains("Écart de total"));
    }

    #[test]
    fn a_line_not_read_already_added_is_shown_done_and_rides_along() {
        let mut review = with_unread_and_discount();
        review.unreadable_done = BTreeSet::from([1]);
        let html = body(&review, &[], Some(&options()));
        assert!(html.contains(
            r#"<li class="ur-done"><span class="ur-text"><code>FROMAGE &lt;RAPE&gt;</code></span><span class="badge ok"><svg"#
        ), "{html}");
        assert!(html.contains(r#"<input type="hidden" name="unreadable_done" value="1"/>"#));
        // Nothing to add any more: no button on it.
        assert_eq!(html.matches("data-ur-pick ").count(), 1);
        assert!(!html.contains("Ajouter la ligne FROMAGE"));
        // Back through the form, still done.
        let mut pairs = Vec::new();
        for input in html.split("<input type=\"hidden\" ").skip(1) {
            let input = input.split('>').next().unwrap();
            let field = |name: &str| {
                input
                    .split(&format!("{name}=\""))
                    .nth(1)
                    .map(|v| v.split('"').next().unwrap().to_string())
            };
            if let (Some(name), Some(value)) = (field("name"), field("value")) {
                pairs.push((name, value));
            }
        }
        assert_eq!(
            parse_review(&pairs, true).unreadable_done,
            BTreeSet::from([1])
        );
    }

    /// The lines not read and the discount come back with the page.
    #[test]
    fn the_lines_not_read_and_the_discount_read_back() {
        let r = parse_review(
            &pairs(&[
                ("unreadable", "BAGUETTE"),
                ("name.0", "Lait"),
                ("unreadable", "FROMAGE RAPE"),
                ("ticket_discount_cents", "-240"),
            ]),
            true,
        );
        assert_eq!(r.unreadable, ["BAGUETTE", "FROMAGE RAPE"]);
        assert_eq!(r.ticket_discount_cents, -240);
        assert_eq!(r.lines.len(), 1);
        // Above 0, or not a number, it is no discount.
        for v in ["12", "abc"] {
            let r = parse_review(&pairs(&[("ticket_discount_cents", v)]), true);
            assert_eq!(r.ticket_discount_cents, 0, "{v}");
        }
    }

    #[test]
    fn every_hook_the_script_reads_is_in_the_markup() {
        let html = body(&read_review(), &[], Some(&options()));
        let script = super::super::receipt::IMPORT_SCRIPT;
        for hook in [
            "data-receipt-review",
            "data-review-summary",
            "data-review-status",
            "data-review-budget",
            "data-review-none",
            "data-importing",
            "ticket_discount_cents",
        ] {
            assert!(html.contains(hook), "{hook} not in the page");
            assert!(script.contains(hook), "{hook} not read by the script");
        }
        for field in [
            r#"name="include.0""#,
            r#"name="price.0""#,
            r#"name="name.new""#,
            r#"name="price.new""#,
        ] {
            assert!(html.contains(field), "{field}");
        }
    }

    #[test]
    fn the_page_is_titled_and_framed_by_the_shell() {
        let html = page(
            &fam(),
            Uuid::nil(),
            &read_review(),
            &[],
            "",
            Some(&options()),
        );
        assert!(html.contains("<title>Vérifier le ticket"), "{html}");
        assert!(html.contains("<h1>Vérifier le ticket</h1>"));
    }

    // -- the type of each line (#1136) -----------------------------------------

    fn typed(item_type: Option<(&str, &str, bool)>, unmatched: Option<&str>) -> ReceiptLine {
        let mut l = read("Lait", ReceiptConfidence::Exact, None);
        l.item_type = item_type.map(|(tag, label, from_link)| ScannedType {
            tag: tag.into(),
            label: label.into(),
            from_link,
            guess: None,
        });
        l.unmatched_category = unmatched.map(str::to_string);
        l
    }

    #[test]
    fn a_line_proposes_the_type_apps_api_gives_and_says_whence() {
        assert_eq!(
            proposal(&typed(
                Some(("en:semi-skimmed-milks", "Laits demi-écrémés", false)),
                None
            )),
            Proposal {
                origin: TypeOrigin::Ticket,
                tag: "en:semi-skimmed-milks".into(),
                label: "Laits demi-écrémés".into(),
            }
        );
        assert_eq!(
            proposal(&typed(Some(("non-food", "Non alimentaire", true)), None)),
            Proposal {
                origin: TypeOrigin::Link,
                tag: "non-food".into(),
                label: "Non alimentaire".into(),
            }
        );
        assert_eq!(
            proposal(&typed(None, Some("en:ales"))),
            Proposal {
                origin: TypeOrigin::Unmatched,
                tag: String::new(),
                label: "en:ales".into(),
            }
        );
        assert_eq!(proposal(&typed(None, None)), Proposal::default());
        // The review opens with the field filled by it, or empty.
        let r = from_analysis(
            &analysis(vec![
                typed(Some(("en:pastas", "Pâtes alimentaires", false)), None),
                typed(None, Some("en:ales")),
            ]),
            &BudgetChoices::default(),
        );
        let first = &r.lines[0];
        assert_eq!(
            (
                first.origin,
                first.proposed.as_str(),
                first.recognised.as_str()
            ),
            (TypeOrigin::Ticket, "en:pastas", "Pâtes alimentaires")
        );
        assert_eq!(
            (first.type_label.as_str(), first.type_tag.as_str()),
            ("Pâtes alimentaires", "en:pastas")
        );
        let second = &r.lines[1];
        assert_eq!(
            (second.origin, second.recognised.as_str()),
            (TypeOrigin::Unmatched, "en:ales")
        );
        assert_eq!(
            (second.type_label.as_str(), second.type_tag.as_str()),
            ("", "")
        );
    }

    /// #1138: a suggestion, or « Non alimentaire » when nothing is
    /// recognised, fills the field, round-trips, and says it is to be
    /// confirmed while the field holds it.
    #[test]
    fn a_guess_fills_the_field_and_says_it_is_to_be_confirmed() {
        let guessed = |tag: &str, label: &str, guess| {
            let mut l = read("Lait", ReceiptConfidence::None, None);
            l.item_type = Some(ScannedType {
                tag: tag.into(),
                label: label.into(),
                from_link: false,
                guess: Some(guess),
            });
            l
        };
        let r = from_analysis(
            &analysis(vec![
                guessed("en:green-olives", "Olives vertes", TypeGuess::Suggestion),
                guessed("non-food", "Non alimentaire", TypeGuess::NonFood),
            ]),
            &BudgetChoices::default(),
        );
        let (olives, other) = (&r.lines[0], &r.lines[1]);
        assert_eq!(
            (
                olives.origin,
                olives.type_label.as_str(),
                olives.type_tag.as_str()
            ),
            (TypeOrigin::Suggestion, "Olives vertes", "en:green-olives")
        );
        assert_eq!(
            (
                other.origin,
                other.type_label.as_str(),
                other.type_tag.as_str()
            ),
            (TypeOrigin::NonFood, "Non alimentaire", "non-food")
        );
        assert_eq!(
            type_note(olives).as_deref(),
            Some("Suggéré d'après une partie du libellé du ticket : à confirmer, vous pouvez le modifier.")
        );
        assert_eq!(
            type_note(other).as_deref(),
            Some("Aucun type reconnu d'après le libellé du ticket : « Non alimentaire » par défaut. Changez-le s'il s'agit d'un aliment.")
        );
        // Changed, the note goes.
        let mut changed = other.clone();
        changed.type_label = "Pâtes".into();
        changed.type_tag = "en:pastas".into();
        assert_eq!(type_note(&changed), None);
        // The origin round-trips through the form.
        for origin in [TypeOrigin::Suggestion, TypeOrigin::NonFood] {
            assert_eq!(TypeOrigin::read(origin.code()), origin);
        }
    }

    fn proposed_line(origin: TypeOrigin) -> ReviewLine {
        ReviewLine {
            origin,
            proposed: "en:semi-skimmed-milks".into(),
            recognised: "Laits demi-écrémés".into(),
            type_label: "Laits demi-écrémés".into(),
            type_tag: "en:semi-skimmed-milks".into(),
            ..line("Lait")
        }
    }

    #[test]
    fn the_note_says_whence_the_type_comes_while_the_field_holds_it() {
        let ticket = proposed_line(TypeOrigin::Ticket);
        assert_eq!(
            type_note(&ticket).as_deref(),
            Some("Proposé d'après la reconnaissance du ticket (« Laits demi-écrémés ») : vérifiez-le, vous pouvez le modifier.")
        );
        assert_eq!(
            type_note(&proposed_line(TypeOrigin::Link)).as_deref(),
            Some("Le type que la famille a déjà donné à ce nom : vous pouvez le modifier.")
        );
        // Changed or emptied, the note no longer holds.
        for changed in [
            ReviewLine {
                type_label: "Laits".into(),
                type_tag: "en:milks".into(),
                ..ticket.clone()
            },
            ReviewLine {
                type_label: String::new(),
                type_tag: String::new(),
                ..ticket.clone()
            },
        ] {
            assert_eq!(type_note(&changed), None);
        }
        let unmatched = ReviewLine {
            origin: TypeOrigin::Unmatched,
            proposed: String::new(),
            recognised: "en:ales".into(),
            ..line("Bière")
        };
        assert_eq!(
            type_note(&unmatched).as_deref(),
            Some("La catégorie reconnue (« en:ales ») n'a pas d'équivalent : choisissez un type, ou laissez vide.")
        );
        let filled = ReviewLine {
            type_label: "Non alimentaire".into(),
            ..unmatched
        };
        assert_eq!(type_note(&filled), None);
        assert_eq!(type_note(&line("Pain")), None);
    }

    #[test]
    fn a_type_left_as_proposed_takes_no_search() {
        assert!(untouched(&proposed_line(TypeOrigin::Ticket)));
        assert!(untouched(&proposed_line(TypeOrigin::Link)));
        // The text changed without a script: the id beside it is stale.
        assert!(!untouched(&ReviewLine {
            type_label: "Laits".into(),
            ..proposed_line(TypeOrigin::Ticket)
        }));
        assert!(!untouched(&ReviewLine {
            type_tag: "en:milks".into(),
            ..proposed_line(TypeOrigin::Ticket)
        }));
        // Nothing proposed: whatever the field holds is read.
        assert!(!untouched(&ReviewLine {
            type_label: "Pâtes".into(),
            type_tag: "en:pastas".into(),
            ..line("Pâtes")
        }));
        assert!(!untouched(&ReviewLine {
            origin: TypeOrigin::Unmatched,
            ..line("Bière")
        }));
    }

    #[test]
    fn the_field_of_a_line_holds_its_type_its_note_and_its_error() {
        let field = line_type_field(&proposed_line(TypeOrigin::Ticket));
        assert_eq!(field.label, "Laits demi-écrémés");
        assert_eq!(field.tag, "en:semi-skimmed-milks");
        assert!(field.note.unwrap().starts_with("Proposé d'après"));
        assert_eq!(field.error, None);
        // The type proposed is offered without a script, even once changed.
        assert_eq!(
            field.suggestions,
            [Found {
                tag: "en:semi-skimmed-milks".into(),
                label: "Laits demi-écrémés".into(),
            }]
        );
        let found = vec![Found {
            tag: "en:pastas".into(),
            label: "Pâtes alimentaires".into(),
        }];
        let wrong = ReviewLine {
            type_label: "Pâtes aliment".into(),
            type_tag: String::new(),
            type_error: Some((TypeError::Unknown, found.clone())),
            ..line("Pâtes")
        };
        let field = line_type_field(&wrong);
        assert_eq!(field.label, "Pâtes aliment");
        assert_eq!(field.error, Some(TypeError::Unknown));
        assert_eq!(field.suggestions, found);
        assert_eq!(line_type_field(&line("Pain")), TypeField::default());
    }

    #[test]
    fn a_line_sends_its_type_and_a_type_in_error_holds_it_back() {
        let sent = validate_line(&proposed_line(TypeOrigin::Ticket), false).unwrap();
        assert_eq!(sent.item_type.as_deref(), Some("en:semi-skimmed-milks"));
        // An empty field, or text no type stands for yet, sends none.
        let sent = validate_line(&line("Pain"), false).unwrap();
        assert_eq!(sent.item_type, None);
        let sent = validate_line(
            &ReviewLine {
                type_label: "  ".into(),
                type_tag: "en:pastas".into(),
                ..line("Pain")
            },
            false,
        )
        .unwrap();
        assert_eq!(sent.item_type, None);
        assert_eq!(
            validate_line(
                &ReviewLine {
                    type_error: Some((TypeError::Unavailable, Vec::new())),
                    ..line("Pain")
                },
                false
            ),
            Err(LineError::TypeInvalid)
        );
        // After the name, the quantity, the date and the price.
        assert_eq!(
            validate_line(
                &ReviewLine {
                    quantity: "0".into(),
                    type_error: Some((TypeError::Unknown, Vec::new())),
                    ..line("Pain")
                },
                false
            ),
            Err(LineError::QuantityMustBePositive)
        );
        // A name past the links' bound takes no type; without one, it is
        // a stock line like any other.
        let long = ReviewLine {
            name: "é".repeat(201),
            ..proposed_line(TypeOrigin::Ticket)
        };
        assert_eq!(
            validate_line(&long, false),
            Err(LineError::NameTooLongForType)
        );
        let at_bound = ReviewLine {
            name: "é".repeat(200),
            ..proposed_line(TypeOrigin::Ticket)
        };
        assert!(validate_line(&at_bound, false).is_ok());
        assert!(validate_line(
            &ReviewLine {
                type_label: String::new(),
                ..long
            },
            false
        )
        .is_ok());
    }

    /// #1156: the bound is apps/api's, as its source writes it.
    #[test]
    fn the_names_bound_is_apps_api_s() {
        let api = include_str!("../../../../api/src/stocks/ingredient_links.rs");
        assert!(
            api.contains(&format!(
                "pub const LINK_NAME_MAX: usize = {LINK_NAME_MAX};"
            )),
            "apps/api's LINK_NAME_MAX is no longer {LINK_NAME_MAX}"
        );
        assert!(LineError::NameTooLongForType
            .text()
            .contains(&format!("{LINK_NAME_MAX} caractères")));
    }

    /// #1156: a name without a word (`***`) takes no type — apps/api
    /// would refuse its link, and the whole lot with it; without one, it
    /// is a stock line like any other.
    #[test]
    fn a_name_without_a_word_takes_no_type() {
        let stars = ReviewLine {
            name: "*** ***".into(),
            ..proposed_line(TypeOrigin::NonFood)
        };
        assert_eq!(
            validate_line(&stars, false),
            Err(LineError::NameWithoutWordForType)
        );
        assert!(validate_line(
            &ReviewLine {
                type_label: String::new(),
                ..stars
            },
            false
        )
        .is_ok());
    }

    /// #1156: the texts to search, once each, on the lines ticked whose
    /// type is no longer the one proposed.
    #[test]
    fn the_types_to_search_are_those_changed_on_the_lines_ticked() {
        let r = review(
            vec![
                proposed_line(TypeOrigin::Ticket),
                ReviewLine {
                    type_label: "Pâtes".into(),
                    ..line("Coquillettes")
                },
                ReviewLine {
                    type_label: " pâtes ".into(),
                    ..line("Spaghetti")
                },
                ReviewLine {
                    type_label: "Riz".into(),
                    included: false,
                    ..line("Riz")
                },
                ReviewLine {
                    type_label: "Non alimentaire".into(),
                    ..line("Lessive")
                },
            ],
            false,
        );
        assert_eq!(type_searches(&r), ["Pâtes"]);
    }

    /// #1156: each line's type is read from the answers; one in error
    /// keeps no id, so that `item_type_tag` is sent back empty.
    #[test]
    fn each_type_is_read_from_the_answers_and_one_in_error_keeps_no_id() {
        let pastas = vec![Found {
            tag: "en:pastas".into(),
            label: "Pâtes".into(),
        }];
        let mut answers = item_type::Answers::new();
        answers.insert("pâtes".into(), Some(pastas.clone()));
        answers.insert("pâtes au blé".into(), Some(pastas.clone()));
        answers.insert("riz".into(), None);
        let with = |label: &str, tag: &str| ReviewLine {
            type_label: label.into(),
            type_tag: tag.into(),
            ..line("Article")
        };
        let mut r = review(
            vec![
                proposed_line(TypeOrigin::Ticket),
                with("Pâtes", ""),
                with("Pâtes au blé", "en:old"),
                with("Riz", "en:rices"),
                with("", "en:pastas"),
                ReviewLine {
                    included: false,
                    ..with("Pâtes au blé", "en:old")
                },
            ],
            false,
        );
        apply_types(&mut r, &answers);
        let got: Vec<(&str, Option<TypeError>)> = r
            .lines
            .iter()
            .map(|l| (l.type_tag.as_str(), l.type_error.as_ref().map(|(e, _)| *e)))
            .collect();
        assert_eq!(
            got,
            [
                ("en:semi-skimmed-milks", None),
                ("en:pastas", None),
                ("", Some(TypeError::Unknown)),
                ("", Some(TypeError::Unavailable)),
                ("", None),
                ("en:old", None),
            ]
        );
        assert_eq!(r.lines[2].type_error, Some((TypeError::Unknown, pastas)));
        let html = line_item(2, &r.lines[2], Some(LineError::TypeInvalid), None);
        assert!(
            html.contains(r#"name="item_type_tag.2" value="""#),
            "{html}"
        );
    }

    #[test]
    fn the_type_of_each_line_and_of_the_line_added_reads_back() {
        let r = parse_review(
            &pairs(&[
                ("name.0", "Lait"),
                ("origin.0", "link"),
                ("proposed.0", "non-food"),
                ("recognised.0", "Non alimentaire"),
                ("item_type.0", "Non alimentaire"),
                ("item_type_tag.0", "non-food"),
                ("name.1", "Bière"),
                ("origin.1", "autre"),
                ("name.new", "Lessive"),
                ("item_type.new", "non alimentaire"),
                ("item_type_tag.new", ""),
            ]),
            true,
        );
        assert_eq!(r.lines.len(), 3);
        let first = &r.lines[0];
        assert_eq!(first.origin, TypeOrigin::Link);
        assert_eq!(first.proposed, "non-food");
        assert_eq!(first.type_label, "Non alimentaire");
        assert_eq!(first.type_tag, "non-food");
        assert_eq!(r.lines[1].origin, TypeOrigin::None);
        assert_eq!(r.lines[1].type_label, "");
        let added = &r.lines[2];
        assert_eq!(added.origin, TypeOrigin::None);
        assert_eq!(added.type_label, "non alimentaire");
        assert_eq!(added.type_error, None);
    }

    #[test]
    fn each_line_and_the_line_to_add_carry_a_type_field() {
        let mut review = read_review();
        review.lines[2].origin = TypeOrigin::Unmatched;
        review.lines[2].proposed = String::new();
        review.lines[2].recognised = "en:ales".into();
        review.lines[2].type_label = String::new();
        review.lines[2].type_tag = String::new();
        let html = body(&review, &[], Some(&options()));
        // Numbered as its line, between the name and the place.
        let at = |needle: &str| {
            html.find(needle)
                .unwrap_or_else(|| panic!("{needle} not in {html}"))
        };
        assert!(at(r#"name="name.0""#) < at(r#"name="item_type.0""#));
        assert!(at(r#"name="item_type.0""#) < at(r#"name="category.0""#));
        assert!(html.contains(r#"id="item-type-1" name="item_type.1" value="Laits""#));
        assert!(html.contains(r#"<input type="hidden" name="item_type_tag.0" value="en:milks"/>"#));
        assert!(html.contains(r#"<input type="hidden" name="origin.0" value="ticket"/>"#));
        assert!(html.contains(r#"<input type="hidden" name="proposed.0" value="en:milks"/>"#));
        assert!(html.contains(r#"<input type="hidden" name="origin.2" value="unmatched"/>"#));
        assert!(html.contains("Proposé d'après la reconnaissance du ticket (« Laits »)"));
        assert!(html.contains("La catégorie reconnue (« en:ales ») n'a pas d'équivalent"));
        assert!(html.contains("ou importez sans type"));
        // Closed, the type follows the place; none, the place alone.
        assert!(
            html.contains(r#"<span class="muted">Frigo · Laits</span>"#),
            "{html}"
        );
        assert_eq!(html.matches(" · Laits</span>").count(), 2);
        // The line to add: the name, the type, then the quantity.
        assert!(at(r#"name="name.new""#) < at(r#"name="item_type.new""#));
        assert!(at(r#"name="item_type.new""#) < at(r#"name="quantity.new""#));
        assert!(html.contains(r#"<input type="hidden" name="item_type_tag.new" value=""/>"#));
        assert!(html.contains(&Script::TypePicker.tag()));
        // The script finds every field by what it reads.
        let script = super::super::item_type::TYPE_PICKER_SCRIPT;
        for hook in [
            "data-type-picker",
            "data-unavailable",
            "type-reset",
            "item_type_tag",
        ] {
            assert!(script.contains(hook), "{hook} not read by the script");
        }
        assert!(super::super::receipt::IMPORT_SCRIPT.contains("type-reset"));
    }

    #[test]
    fn a_type_in_error_comes_back_with_its_line_open() {
        let mut review = read_review();
        review.lines[1].type_label = "Pâtes aliment".into();
        review.lines[1].type_tag = String::new();
        review.lines[1].type_error = Some((
            TypeError::Unknown,
            vec![Found {
                tag: "en:pastas".into(),
                label: "Pâtes alimentaires".into(),
            }],
        ));
        let html = page_body(
            Uuid::nil(),
            &review,
            &[None, Some(LineError::TypeInvalid), None],
            &banner(422, "lines"),
            Some(&options()),
            None,
        );
        assert_eq!(html.matches("<details open>").count(), 1);
        assert!(html.contains("À corriger"));
        assert!(html.contains(r#"id="item-type-1" name="item_type.1" value="Pâtes aliment""#));
        assert!(html.contains(r#"id="item-type-err-1">Ce type n'existe pas."#));
        assert!(html.contains(r#"<option value="Pâtes alimentaires"></option>"#));
        // No type is said in the summary while it is wrong.
        assert!(!html.contains(" · Pâtes aliment</span>"));
        // A name too long for a type is said under the name.
        let html = page_body(
            Uuid::nil(),
            &read_review(),
            &[Some(LineError::NameTooLongForType), None, None],
            &banner(422, "lines"),
            Some(&options()),
            None,
        );
        assert!(html.contains(r#"name="name.0" value="Lait &lt;demi&gt;" aria-invalid="true" aria-describedby="error-0""#), "{html}");
        assert!(
            html.contains("Avec un type d'article, le nom ne peut pas dépasser 200 caractères.")
        );
    }

    // -- the route, against a simulated apps/api ---------------------------------

    mod route {
        use std::sync::{Arc, Mutex};

        use axum::body::Body;
        use axum::http::{header, HeaderMap, Method, Request, StatusCode};
        use axum::response::IntoResponse;
        use axum::routing::{get, post};
        use axum::{Json, Router};
        use manage_our_home_http_guard::{BodyReadLimits, UploadGate};
        use tower::ServiceExt;
        use uuid::Uuid;

        use crate::state::AppState;

        async fn me(headers: HeaderMap) -> axum::response::Response {
            match headers.get(header::COOKIE) {
                Some(_) => Json(serde_json::json!({
                    "user_id": Uuid::from_u128(9),
                    "email": "membre@example.test",
                    "display_name": "Membre",
                    "email_verified": true,
                }))
                .into_response(),
                None => StatusCode::UNAUTHORIZED.into_response(),
            }
        }

        /// apps/api: the member owns one family; the import answers
        /// `status` with `body`, and keeps what it was sent.
        async fn web(
            status: StatusCode,
            body: serde_json::Value,
        ) -> (Router, Arc<Mutex<Vec<serde_json::Value>>>) {
            let sent = Arc::new(Mutex::new(Vec::new()));
            let kept = sent.clone();
            let searched = sent.clone();
            let api = Router::new()
                .route("/auth/me", get(me))
                .route(
                    "/groups",
                    get(|| async {
                        Json(serde_json::json!([{
                            "group_id": Uuid::nil(),
                            "name": "Foyer",
                            "role": "owner",
                        }]))
                    }),
                )
                .route(
                    "/groups/{gid}",
                    get(|| async {
                        Json(serde_json::json!({
                            "id": Uuid::nil(),
                            "name": "Foyer",
                            "members": [{
                                "user_id": Uuid::from_u128(9),
                                "role": "owner",
                                "display_name": "Membre",
                                "email": "membre@example.test",
                            }],
                        }))
                    }),
                )
                .route(
                    "/groups/{gid}/budget-categories",
                    get(|| async { Json(serde_json::json!({ "categories": [] })) }),
                )
                // One stock line, « Lait » in litres.
                .route(
                    "/groups/{gid}/stock-items",
                    get(|| async {
                        Json(serde_json::json!({ "items": [{
                            "id": Uuid::from_u128(77), "group_id": Uuid::nil(),
                            "created_by": Uuid::nil(), "name": "Lait", "category": "Frigo",
                            "quantity": 6.0, "unit": "L", "reorder_threshold": null,
                            "low_stock": false, "expires_on": null,
                            "expiry_status": "unknown", "barcode": null,
                        }] }))
                    }),
                )
                .route(
                    "/groups/{gid}/receipts/{rid}/import",
                    post(move |Json(lot): Json<serde_json::Value>| async move {
                        kept.lock().unwrap().push(lot);
                        (status, Json(body))
                    }),
                )
                // The taxonomy knows « Pâtes alimentaires » alone; each
                // search is kept beside the lots sent, as `{"search": …}`.
                .route(
                    "/taxonomy/search",
                    post(move |Json(q): Json<serde_json::Value>| async move {
                        let query = q["query"].as_str().unwrap_or_default().to_lowercase();
                        searched.lock().unwrap().push(serde_json::json!({ "search": query }));
                        let results = if query.starts_with("pât") {
                            serde_json::json!([{ "tag": "en:pastas", "label": "Pâtes alimentaires" }])
                        } else {
                            serde_json::json!([])
                        };
                        Json(serde_json::json!({ "results": results }))
                    }),
                );
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(async move { axum::serve(listener, api).await.unwrap() });
            let router = crate::build_router(AppState {
                http: reqwest::Client::new(),
                api_internal_base_url: format!("http://{addr}"),
                api_public_base_url: "/api".into(),
                body_read_limits: BodyReadLimits::PRODUCTION,
                upload_gate: UploadGate::new(8, 2),
                shutdown: manage_our_home_http_guard::Shutdown::new(),
            });
            (router, sent)
        }

        fn request(form: &str) -> Request<Body> {
            Request::builder()
                .method(Method::POST)
                .uri(format!("/stocks/receipt/{}/import", Uuid::from_u128(1044)))
                .header(header::COOKIE, "session=1")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(form.to_string()))
                .unwrap()
        }

        const FORM: &str = "store=SUPER+U&purchased_on=2026-11-28&to_budget=1\
            &include.0=1&label.0=LAIT&confidence.0=exact&name.0=Lait&category.0=Frigo\
            &quantity.0=6&unit.0=L&expires_on.0=&mode.0=new&merge_label.0=&price.0=7%2C14&budget_category.0=\
            &label.1=SAC&confidence.1=exact&name.1=Sac&quantity.1=1&unit.1=&mode.1=new&price.1=0%2C10\
            &name.new=Pain&quantity.new=1&unit.new=&price.new=1%2C90";

        async fn answer(router: Router, form: &str) -> (StatusCode, Option<String>, String) {
            let resp = router.oneshot(request(form)).await.unwrap();
            let status = resp.status();
            let location = resp
                .headers()
                .get(header::LOCATION)
                .map(|v| v.to_str().unwrap().to_string());
            let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
                .await
                .unwrap();
            (status, location, String::from_utf8(bytes.to_vec()).unwrap())
        }

        #[tokio::test]
        async fn the_lines_ticked_are_sent_and_the_stocks_told_what_was_written() {
            let line = |mode: &str, expense: bool| {
                serde_json::json!({
                    "index": 0,
                    "mode": mode,
                    "stock_item": {
                        "id": Uuid::nil(), "group_id": Uuid::nil(), "created_by": Uuid::nil(),
                        "name": "Lait", "category": null, "quantity": 6.0, "unit": "L",
                        "reorder_threshold": null, "low_stock": false, "expires_on": null,
                        "expiry_status": "unknown", "barcode": null,
                    },
                    "budget_entry": if expense { serde_json::json!({
                        "id": Uuid::nil(), "group_id": Uuid::nil(), "created_by": Uuid::nil(),
                        "name": "Lait", "amount": 7.14, "spent_at": "2026-11-28",
                        "created_at": "2026-11-28T10:00:00Z", "updated_at": "2026-11-28T10:00:00Z",
                    }) } else { serde_json::Value::Null },
                })
            };
            let (router, sent) = web(
                StatusCode::OK,
                serde_json::json!({
                    "receipt_id": Uuid::from_u128(1044),
                    "kept": true,
                    "lines": [line("merge", true), line("new", true)],
                }),
            )
            .await;
            let (status, location, _) = answer(router, FORM).await;
            assert_eq!(status, StatusCode::SEE_OTHER);
            assert_eq!(
                location.as_deref(),
                Some("/stocks?notice=receipt_imported&added=2&merged=1&expenses=2")
            );
            let sent = sent.lock().unwrap();
            assert_eq!(sent.len(), 1);
            let lot = &sent[0];
            assert_eq!(lot["to_budget"], true);
            assert_eq!(lot["paid_by"], serde_json::Value::Null);
            let names: Vec<&str> = lot["lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| l["name"].as_str().unwrap())
                .collect();
            // The unticked « Sac » stays out; the line added by hand is in.
            assert_eq!(names, ["Lait", "Pain"]);
            assert_eq!(lot["lines"][0]["price_cents"], 714);
            assert_eq!(lot["lines"][0]["category"], "Frigo");
            assert_eq!(lot["lines"][1]["price_cents"], 190);
        }

        #[tokio::test]
        async fn a_merge_left_without_its_stock_line_is_pointed_at_and_nothing_sent() {
            let (router, sent) = web(StatusCode::OK, serde_json::json!({})).await;
            // Renamed, the line no longer matches « Lait » in the stock.
            let form = FORM
                .replace("name.0=Lait", "name.0=Lait+d%27avoine")
                .replace("mode.0=new", "mode.0=merge");
            let (status, _, html) = answer(router, &form).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert!(html.contains("corrigez les lignes signalées"), "{html}");
            assert_eq!(html.matches("<details open>").count(), 1);
            assert!(html.contains(
                r#"<p class="field-error" id="error-0">Aucune ligne de stock de ce nom et de cette unité"#
            ));
            assert!(sent.lock().unwrap().is_empty());
        }

        #[tokio::test]
        async fn a_merge_that_finds_its_stock_line_is_sent() {
            let (router, sent) = web(
                StatusCode::OK,
                serde_json::json!({ "receipt_id": Uuid::from_u128(1044), "kept": true, "lines": [] }),
            )
            .await;
            let form = FORM.replace("mode.0=new", "mode.0=merge");
            let (status, _, _) = answer(router, &form).await;
            assert_eq!(status, StatusCode::SEE_OTHER);
            assert_eq!(sent.lock().unwrap().len(), 1);
        }

        #[tokio::test]
        async fn every_line_left_out_is_told_once_and_nothing_sent() {
            let (router, sent) = web(StatusCode::OK, serde_json::json!({})).await;
            let form = FORM
                .replace("&include.0=1", "")
                .replace("&name.new=Pain", "&name.new=");
            let (status, _, html) = answer(router, &form).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert_eq!(
                html.matches("Toutes les lignes sont exclues").count(),
                1,
                "{html}"
            );
            assert!(html.contains(r#"data-review-none>Toutes les lignes sont exclues"#));
            assert!(sent.lock().unwrap().is_empty());
        }

        #[tokio::test]
        async fn a_line_in_error_is_shown_again_and_nothing_sent() {
            let (router, sent) = web(StatusCode::OK, serde_json::json!({})).await;
            let form = FORM.replace("quantity.0=6", "quantity.0=0");
            let (status, _, html) = answer(router, &form).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert!(html.contains("corrigez les lignes signalées"), "{html}");
            assert!(html.contains("<details open>"));
            assert!(html.contains(r#"name="quantity.0" value="0" aria-invalid="true""#));
            // What was typed comes back: the line added by hand, a line now.
            assert!(html.contains(r#"name="name.2" value="Pain""#), "{html}");
            assert!(html.contains("Ticket du 28/11/2026 · SUPER U"));
            assert!(sent.lock().unwrap().is_empty());
        }

        /// Each type is read (#1136): one left as proposed without a
        /// search, one typed by hand searched once, « Non alimentaire »
        /// without one; each sent with its line.
        #[tokio::test]
        async fn each_type_is_read_then_sent_with_its_line() {
            let (router, sent) = web(
                StatusCode::OK,
                serde_json::json!({ "receipt_id": Uuid::from_u128(1044), "kept": true, "lines": [] }),
            )
            .await;
            let form = format!(
                "{FORM}&origin.0=ticket&proposed.0=en%3Amilks&recognised.0=Laits\
                 &item_type.0=Laits&item_type_tag.0=en%3Amilks\
                 &include.1=1&item_type.1=p%C3%A2tes+alimentaires&item_type_tag.1=\
                 &item_type.new=non+alimentaire&item_type_tag.new="
            );
            let (status, _, html) = answer(router, &form).await;
            assert_eq!(status, StatusCode::SEE_OTHER, "{html}");
            let sent = sent.lock().unwrap();
            assert_eq!(
                sent.iter().filter(|v| v.get("search").is_some()).count(),
                1,
                "{sent:?}"
            );
            let lot = sent.iter().find(|v| v.get("lines").is_some()).unwrap();
            let types: Vec<_> = lot["lines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| l["item_type"].clone())
                .collect();
            assert_eq!(types, ["en:milks", "en:pastas", "non-food"]);
        }

        /// A type no search finds comes back in error, the line open, and
        /// nothing is sent.
        #[tokio::test]
        async fn a_type_no_type_bears_comes_back_in_error_and_nothing_sent() {
            let (router, sent) = web(StatusCode::OK, serde_json::json!({})).await;
            let form = format!("{FORM}&item_type.0=Zzz&item_type_tag.0=en%3Amilks");
            let (status, _, html) = answer(router, &form).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert!(html.contains("corrigez les lignes signalées"), "{html}");
            assert!(html.contains("<details open>"));
            assert!(html.contains(r#"id="item-type-0" name="item_type.0" value="Zzz""#));
            assert!(html.contains("Ce type n'existe pas."));
            assert!(sent
                .lock()
                .unwrap()
                .iter()
                .all(|v| v.get("lines").is_none()));
        }

        #[tokio::test]
        async fn a_refusal_of_apps_api_keeps_the_corrections() {
            let (router, _) = web(
                StatusCode::FORBIDDEN,
                serde_json::json!({ "error": "forbidden" }),
            )
            .await;
            let (status, _, html) = answer(router, FORM).await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
            assert!(html.contains("Vous n'avez pas accès au budget"), "{html}");
            assert!(html.contains(r#"name="price.0" value="7,14""#));
            assert!(html.contains(r#"name="to_budget" value="1" data-review-budget checked"#));
        }
    }

    // -- after the import ----------------------------------------------------------

    fn imported(mode: ReceptionMode, expense: bool) -> ImportedReceiptLine {
        use manage_our_home_shared::dto::budget::BudgetEntryResponse;
        ImportedReceiptLine {
            index: 0,
            mode,
            stock_item: stock("Lait", 1.0, "L"),
            budget_entry: expense.then(|| BudgetEntryResponse {
                id: Uuid::nil(),
                group_id: Uuid::nil(),
                created_by: Uuid::nil(),
                grocery_items: Vec::new(),
                category_id: None,
                paid_by: None,
                receipt_id: None,
                name: "Lait".into(),
                amount: 1.0,
                spent_at: NaiveDate::from_ymd_opt(2026, 11, 28).unwrap(),
                created_at: chrono::Utc::now(),
                updated_at: chrono::Utc::now(),
            }),
        }
    }

    #[test]
    fn the_stocks_are_told_what_the_import_wrote() {
        let response = ReceiptImportResponse {
            receipt_id: Uuid::nil(),
            kept: true,
            lines: vec![
                imported(ReceptionMode::Merge, true),
                imported(ReceptionMode::New, true),
                imported(ReceptionMode::New, false),
            ],
        };
        assert_eq!(
            import_target(&response),
            "/stocks?notice=receipt_imported&added=3&merged=1&expenses=2"
        );
        let response = ReceiptImportResponse {
            kept: false,
            ..response
        };
        assert_eq!(
            import_target(&response),
            "/stocks?notice=receipt_imported&added=3&merged=1"
        );
    }

    #[test]
    fn each_refusal_has_its_banner() {
        assert!(banner(403, "forbidden").contains("Vous n'avez pas accès au budget"));
        assert!(banner(409, "receipt_already_imported").contains("Ce ticket a déjà été importé."));
        assert!(banner(409, "receipt_already_imported").contains(r#"<a href="/stocks">"#));
        assert!(banner(409, "no_stock_to_merge").contains("Nouvelle ligne de stock"));
        assert!(banner(400, "paid_by_not_a_member").contains("payeur"));
        assert!(banner(400, "too_many_lines").contains("trop de lignes"));
        assert!(banner(409, "link_limit_reached").contains("importez ces lignes sans type"));
        assert!(banner(400, "unknown_tag").contains("Un type d'article choisi n'existe plus"));
        assert!(banner(422, "lines").contains("corrigez les lignes signalées"));
        assert!(banner(422, "lines_required").contains("il n'y a rien à importer"));
        assert!(banner(400, "lines_required").contains("il n'y a rien à importer"));
        assert!(banner(503, "unavailable").contains("Vos corrections sont conservées"));
        assert!(banner(500, "").contains("Vos corrections sont conservées"));
        for (status, code) in [(403, "forbidden"), (404, "not_found"), (503, "unavailable")] {
            let b = banner(status, code);
            assert!(
                b.starts_with(r#"<p class="notice error" role="alert">"#),
                "{b}"
            );
        }
    }
}
