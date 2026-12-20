//! `/stocks/new` — manually add a stock item (name, category, quantity, unit,
//! reorder threshold, expiry date). The empty-name / negative-quantity /
//! negative-threshold rules are pre-validated by the shared
//! `validate_item_form` (inline error, no round trip); the backend's matching
//! 400s are mapped defensively. A blank unit becomes "unité"
//! (`normalize_unit`, #458). Any member may create, so 403 isn't reachable
//! via the UI. Success (201) → PRG `/stocks?notice=item_created`.
//!
//! Barcode (#402): `POST /stocks/new/scan` (field `scan`) asks apps/api what
//! the code stands for (`POST /groups/:id/stock-items/scan`, which fills the
//! Open Food Facts cache and the throttle's counters, hence a `POST` here
//! too, #782) and offers, in order:
//! the "Déjà en stock" screen when an article of the family carries the code
//! (its "+1" — one pack, « +400 g », when Open Food Facts' size is in the
//! article's unit, #807 — is the quantity adjustment any member may make, and a button
//! creates another article anyway, without the code); otherwise the form,
//! pre-filled from Open Food Facts when the product is known, with the code
//! in a hidden field; a weighing label, an unknown product or a nameless
//! record get the same form, empty but for the code; a string that is no
//! code gets the form and a message. The `scan` value comes from the
//! "Code-barres" field — a POST form — or from the photo of the barcode
//! (`POST /stocks/new/photo`, decoded in memory by `photo::decode_photo`,
//! which answers with the same page), both without JavaScript. A photo that
//! yields no code lands on `?photo=<error>`: take the photo again, or type
//! the code, and the scan runs again — never straight to the manual form.
//! `GET /stocks/new?scan=<raw>` looks nothing up: it only puts the code in
//! the field, for the member to send.
//!
//! GS1 2D codes (#403): a DataMatrix or QR code may carry an expiry date,
//! which apps/api reads and returns with the product. It pre-fills the
//! form's date, marked "lue sur le code", for the member to check; on
//! "Déjà en stock", a sooner date than the article's is proposed through
//! the edit form, never written by the scan.
//!
//! Without such a date, a known product's Open Food Facts category may
//! propose one (#404, apps/api's `stocks::shelf_life`): the form shows it
//! "proposée d'après la catégorie …", for the member to check. The date
//! field also gets "+3 j", "+1 sem." and "+1 mois" shortcuts, put there by
//! `app::ENHANCE_SCRIPT` (`data-expiry-shortcuts`) and counted from the
//! browser's day: without JavaScript the field is typed by hand.
//!
//! "Pas de date de péremption" (#804), under the date, says none is wanted:
//! checked, the server saves no date, whatever the field holds, and
//! `app::ENHANCE_SCRIPT` empties and disables the field and its shortcuts
//! (unchecked, the field gets back the date it held). Without JavaScript
//! the box works the same, the server ignoring the field.
//!
//! « Type d'article » (#1135, `item_type`), under the name: written as the
//! family's link for the article's name once the article is created; a
//! scan pre-fills it with the type apps/api proposes. A name no type
//! bears sends the form back, nothing written.

use axum::extract::{Multipart, Query, State};
use axum::http::HeaderMap;
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::Form;
use chrono::NaiveDate;
use manage_our_home_shared::dto::stocks::{
    CreateStockItemRequest, ExpiresOnSource, ScanRequest, ScanResult, ScannedProduct,
    StockItemResponse,
};
use manage_our_home_shared::validation::stocks::{
    format_quantity, normalize_unit, parse_pack_size, validate_item_form, ItemFormError,
    DEFAULT_UNIT,
};
use uuid::Uuid;

use crate::app::{html_escape, shell_with_header, Width};
use crate::assets::{Script, Vendored};
use crate::icons::{icon, icon_link, Icon};
use crate::layout::CurrentUser;
use crate::state::{api_request_auth, AppState};

use crate::routes::account::allergies::Found;

use super::item_type::{
    apply as apply_link, family_types, read as read_type, scanned_field, type_field, LinkOp,
    Propose, TypeField,
};
use super::photo::{decode_photo, PhotoError, DECODES, MAX_PHOTO_BYTES};
use super::{
    can_modify, family_context, fmt_date, fmt_num, forbidden_page, service_unavailable_page,
    stocks_cookie, FamilyContext,
};

/// The shared item form fields, used by both create and edit. `quantity` /
/// `reorder_threshold` arrive as strings and are parsed in the handler.
#[derive(serde::Deserialize, Default)]
pub struct ItemForm {
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub quantity: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub reorder_threshold: String,
    /// `YYYY-MM-DD` from the `<input type="date">`, empty for no date.
    #[serde(default)]
    pub expires_on: String,
    /// The scanned code (#402), carried by a hidden field of the creation
    /// form; empty for an article entered without one.
    #[serde(default)]
    pub barcode: String,
    /// "Pas de date de péremption" (#804): present when checked, and then
    /// `expires_on` is ignored (`chosen_expires_on`).
    #[serde(default)]
    pub no_expiry: Option<String>,
    /// The article's type as typed or chosen (#1135, `item_type::choose`).
    #[serde(default)]
    pub item_type: String,
    /// The id of the type chosen in the list, put there by the script.
    #[serde(default)]
    pub item_type_tag: String,
    /// Where `expires_on` comes from when the member did not type it: the
    /// field says so. Never sent by the browser.
    #[serde(skip)]
    pub expires_on_origin: DateOrigin,
}

/// Where the date in the form comes from, said next to the field.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum DateOrigin {
    /// The article's own date, or none: nothing to say.
    #[default]
    Member,
    /// Read on a GS1 code (#403).
    Code,
    /// The scan's day plus the shelf life of this Open Food Facts category,
    /// by its French name (#404).
    Category(String),
}

/// The date a scan proposes, and where it comes from (`DateOrigin`).
/// A date without a source is left out rather than shown as the member's.
pub(crate) fn proposed_date(scan: &ScanResult) -> Option<(NaiveDate, DateOrigin)> {
    let origin = match scan.expires_on_source? {
        ExpiresOnSource::Gs1 => DateOrigin::Code,
        ExpiresOnSource::Category => {
            DateOrigin::Category(scan.expires_on_category.clone().unwrap_or_default())
        }
    };
    Some((scan.expires_on?, origin))
}

/// French copy for a stock-item form error code.
pub(crate) fn error_message(code: &str) -> &'static str {
    match code {
        "invalid_barcode" => {
            "Ce code-barres n'est pas reconnu : un EAN-13, un EAN-8, un UPC-A ou un code GS1 (DataMatrix, QR) est attendu."
        }
        "barcode_already_in_stock" => {
            "Un article de la famille porte déjà ce code-barres : celui-ci sera ajouté sans code si vous validez à nouveau."
        }
        "name_required" => "Le nom est obligatoire.",
        "quantity_must_be_non_negative" => "La quantité ne peut pas être négative.",
        "reorder_threshold_must_be_non_negative" => "Le seuil de réappro ne peut pas être négatif.",
        "quantity_too_large" => super::QUANTITY_TOO_LARGE_MESSAGE,
        "reorder_threshold_too_large" => super::THRESHOLD_TOO_LARGE_MESSAGE,
        "invalid_expires_on" => "La date de péremption n'est pas une date valide.",
        "unavailable" => "Service momentanément indisponible, merci de réessayer.",
        _ => "Une erreur est survenue, merci de réessayer.",
    }
}

/// Maps a shared `ItemFormError` to the backend's matching error code, so the
/// inline message and a defensively-mapped 400 read identically.
pub(crate) fn form_error_code(err: ItemFormError) -> &'static str {
    err.code()
}

/// Parses a form quantity string to a non-negative `f64`, defaulting an empty
/// input to `0.0`. Returns `None` only on an unparseable value.
pub(crate) fn parse_quantity(s: &str) -> Option<f64> {
    let t = s.trim();
    if t.is_empty() {
        Some(0.0)
    } else {
        t.parse::<f64>().ok()
    }
}

/// Parses an optional threshold: empty string → `None` (no threshold), else a
/// parsed `f64` wrapped in `Some`. `Err(())` on an unparseable value.
pub(crate) fn parse_threshold(s: &str) -> Result<Option<f64>, ()> {
    let t = s.trim();
    if t.is_empty() {
        Ok(None)
    } else {
        t.parse::<f64>().map(Some).map_err(|_| ())
    }
}

/// Parses the optional expiry date: empty → `Ok(None)` (no date), a
/// `YYYY-MM-DD` date → `Ok(Some)`, anything else → `Err(())`. Unlike the
/// budget date, a bad value is refused rather than dropped: silently losing
/// an expiry date would hide the very warning the field exists for.
pub(crate) fn parse_expires_on(s: &str) -> Result<Option<NaiveDate>, ()> {
    let t = s.trim();
    if t.is_empty() {
        Ok(None)
    } else {
        NaiveDate::parse_from_str(t, "%Y-%m-%d")
            .map(Some)
            .map_err(|_| ())
    }
}

/// The date to save: none when "Pas de date de péremption" is checked,
/// whatever the field holds — typed, proposed by a scan, even unreadable
/// (#804) — else the field's (`parse_expires_on`). The box wins: the script
/// empties the field, but without it the field is sent as it was.
pub(crate) fn chosen_expires_on(no_expiry: bool, typed: &str) -> Result<Option<NaiveDate>, ()> {
    if no_expiry {
        Ok(None)
    } else {
        parse_expires_on(typed)
    }
}

/// The units the unit field suggests (#527), the mock-up's list: the
/// default, the symbols, then the named units.
pub(crate) const UNITS: [&str; 10] = [
    DEFAULT_UNIT,
    "g",
    "kg",
    "cl",
    "L",
    "paquet",
    "pot",
    "boîte",
    "sachet",
    "tranche",
];

/// The places the place field suggests (#527).
pub(crate) const PLACES: [&str; 3] = ["Frigo", "Placard", "Congélateur"];

/// A `<datalist>` of `values`, in their order: what the browser suggests
/// on its own, and the one source the ▾ list is built from by
/// `enhance.js` (#803). The default unit carries `data-note`, the word the
/// ▾ list writes beside it; the browser's own suggestions ignore it.
pub(crate) fn datalist(id: &str, values: &[&str]) -> String {
    let options: String = values
        .iter()
        .map(|v| {
            let note = if *v == DEFAULT_UNIT {
                r#" data-note="défaut""#
            } else {
                ""
            };
            format!(r#"<option value="{}"{note}></option>"#, html_escape(v))
        })
        .collect();
    format!(r#"<datalist id="{id}">{options}</datalist>"#)
}

/// A free-text field with its suggestions (#803): the field, its datalist,
/// and the ▾ button that opens them all as a list. The button and the
/// (empty) list are `hidden`: `enhance.js` shows the one and fills the
/// other from the datalist, so without JavaScript the field is what it was.
pub(crate) struct Combo {
    name: &'static str,
    label: &'static str,
    placeholder: &'static str,
    pub(crate) list: &'static str,
    values: &'static [&'static str],
    button: &'static str,
    listbox: &'static str,
    /// Two columns: the ten units, not the three places.
    two: bool,
}

pub(crate) const UNIT_COMBO: Combo = Combo {
    name: "unit",
    label: "Unité",
    placeholder: "unité si vide (ex. kg, L)",
    list: "units",
    values: &UNITS,
    button: "Voir les unités",
    listbox: "Unités",
    two: true,
};

/// The place, stored as the article's `category`: labelled « Lieu »
/// (#1135) since « Type d'article » stands beside it.
pub(crate) const PLACE_COMBO: Combo = Combo {
    name: "category",
    label: "Lieu",
    placeholder: "Optionnel (ex. Frigo, Placard)",
    list: "places",
    values: &PLACES,
    button: "Voir les lieux",
    listbox: "Lieux",
    two: false,
};

fn combo_field(c: &Combo, value: &str) -> String {
    let control = combo_control(c, value, None);
    // The field and its datalist in one `.field`: the one combo of its kind
    // on the page.
    format!(
        "{}\n{}</div>",
        control.strip_suffix("</div>").unwrap_or(&control),
        datalist(c.list, c.values)
    )
}

/// The field and its ▾, without the datalist it suggests from. `index`
/// numbers the field of one line among several (`unit.3`, its ids
/// `item-unit-3` and `units-list-3`), where the page then writes the
/// datalist once (`datalist`) for all its lines (#1044).
pub(crate) fn combo_control(c: &Combo, value: &str, index: Option<usize>) -> String {
    let Combo {
        name,
        label,
        placeholder,
        list,
        button,
        listbox,
        ..
    } = c;
    let (field, suffix) = match index {
        Some(i) => (format!("{name}.{i}"), format!("-{i}")),
        None => (name.to_string(), String::new()),
    };
    format!(
        r#"<div class="field"><label for="item-{name}{suffix}">{label}</label>
<div class="combo"><input type="text" id="item-{name}{suffix}" name="{field}" value="{value}" placeholder="{placeholder}" list="{list}"/><button type="button" class="secondary" aria-label="{button}" aria-expanded="false" aria-controls="{list}-list{suffix}" data-combo hidden>{chevron}</button><ul class="combo-list{two}" id="{list}-list{suffix}" role="listbox" aria-label="{listbox}" hidden></ul></div></div>"#,
        value = html_escape(value),
        chevron = icon(Icon::Expand),
        two = if c.two { " two" } else { "" },
    )
}

/// Renders the item form fields (shared markup, pre-filled). Used by create
/// (empty defaults) and edit (existing values).
#[allow(clippy::too_many_arguments)]
pub(crate) fn form_fields(
    name: &str,
    item_type: &str,
    category: &str,
    quantity: &str,
    unit: &str,
    reorder_threshold: &str,
    expires_on: &str,
    expires_on_origin: &DateOrigin,
    no_expiry: bool,
) -> String {
    // Next to the field, so the member checks it before saving; none when
    // no date is wanted (#804), and `data-expiry-note` lets the script hide
    // it when the box gets checked.
    let origin_note = match expires_on_origin {
        _ if no_expiry => String::new(),
        DateOrigin::Member => String::new(),
        DateOrigin::Code => {
            "\n<span class=\"muted\" data-expiry-note>Lue sur le code : vérifiez-la, vous pouvez la corriger.</span>"
                .to_string()
        }
        DateOrigin::Category(label) => {
            let category = if label.is_empty() {
                "du produit".to_string()
            } else {
                format!("« {} »", html_escape(label))
            };
            format!("\n<span class=\"muted\" data-expiry-note>Proposée d'après la catégorie {category} : vérifiez-la, vous pouvez la corriger.</span>")
        }
    };
    // The mock-up's order (#527): name, the article's type (#1135, rendered
    // by `item_type::type_field`), quantity and unit side by side, the
    // place, the date, the threshold. The unit and the place stay free
    // text; the `<datalist>`s suggest the mock-up's values, and a ▾ opens
    // them all (#803).
    format!(
        r#"<label>Nom <input type="text" name="name" required value="{name}"/></label>
{item_type}
<div class="pair">
<label>Quantité <input type="number" name="quantity" step="any" min="0" value="{quantity}"/></label>
{unit}
</div>
{category}
<label>Date de péremption
<input type="date" name="expires_on" value="{expires_on}" data-expiry-shortcuts/>{origin_note}
<span class="muted">Optionnel. Si l'article en a plusieurs, la plus proche.</span>
</label>
<label class="field inline"><input type="checkbox" name="no_expiry" value="1"{checked}/> Pas de date de péremption</label>
<label>Seuil de réappro
<input type="number" name="reorder_threshold" step="any" min="0" value="{reorder_threshold}" placeholder="Optionnel — laisser vide pour aucun seuil"/>
<span class="muted">En dessous ou à ce niveau, l'article est signalé « stock bas ». Partagé au niveau de la famille.</span>
</label>"#,
        name = html_escape(name),
        category = combo_field(&PLACE_COMBO, category),
        quantity = html_escape(quantity),
        unit = combo_field(&UNIT_COMBO, unit),
        reorder_threshold = html_escape(reorder_threshold),
        expires_on = html_escape(expires_on),
        checked = if no_expiry { " checked" } else { "" },
    )
}

/// The article name the form is pre-filled with when the pack size is not
/// read as a quantity (`prefilled_form`): the product's name, with
/// its pack size in parentheses when Open Food Facts gives one and the name
/// does not already carry it — two sizes of a product are two codes, so two
/// articles, which the name alone would not tell apart.
pub(crate) fn product_label(product: &ScannedProduct) -> String {
    match product.quantity.as_deref() {
        Some(size) if !product.name.to_lowercase().contains(&size.to_lowercase()) => {
            format!("{} ({size})", product.name)
        }
        _ => product.name.clone(),
    }
}

/// What a scan pre-fills: the product's name with its pack size as the
/// quantity and the unit when `parse_pack_size` reads it (#805: « 500 g »
/// is 500 g), else the product's label (`product_label`) and one unit in
/// hand; the code in the hidden field unless `with_code` is false
/// ("créer quand même un autre article": one article per code), and the
/// date the scan proposes (`proposed_date`), with where it comes from.
/// Every value lands in an editable field.
pub(crate) fn prefilled_form(
    code: &str,
    product: Option<&ScannedProduct>,
    with_code: bool,
    proposed: Option<(NaiveDate, DateOrigin)>,
) -> ItemForm {
    let (expires_on, expires_on_origin) = match proposed {
        Some((on, origin)) => (on.format("%Y-%m-%d").to_string(), origin),
        None => Default::default(),
    };
    let pack = product.and_then(|p| p.quantity.as_deref().and_then(parse_pack_size));
    let (name, quantity, unit) = match (product, pack) {
        // `fmt_num` writes a point: the value an `<input type="number">`
        // takes.
        (Some(p), Some(pack)) => (p.name.clone(), fmt_num(pack.quantity), pack.unit),
        (p, _) => (
            p.map(product_label).unwrap_or_default(),
            "1".to_string(),
            DEFAULT_UNIT.to_string(),
        ),
    };
    ItemForm {
        name,
        quantity,
        unit,
        barcode: if with_code {
            code.to_string()
        } else {
            String::new()
        },
        expires_on,
        expires_on_origin,
        ..Default::default()
    }
}

/// The date a GS1 code carries, proposed for the article already in stock
/// (#403) when it comes sooner than the article's own, or the article has
/// none. Never written without the member's say.
pub(crate) fn date_to_propose(
    read: Option<NaiveDate>,
    current: Option<NaiveDate>,
) -> Option<NaiveDate> {
    let read = read?;
    match current {
        Some(current) if current <= read => None,
        _ => Some(read),
    }
}

/// The ODbL attribution Open Food Facts' data requires wherever it is shown
/// or used: here, and under the recipe suggestions, whose stock matching
/// goes through its category taxonomy (#406).
pub(crate) const OFF_ATTRIBUTION: &str = r#"<p class="muted">Données produits : <a href="https://world.openfoodfacts.org">Open Food Facts</a>, <a href="https://opendatacommons.org/licenses/odbl/1-0/">ODbL</a>.</p>"#;

/// « Scanner en direct » (#807): reads the camera's preview on the device and
/// sends the « Code-barres » form with the first code it reads. Loaded by
/// `scan_block`, right after the block it drives (`assets::Script::LiveScan`).
pub(crate) const LIVE_SCAN_SCRIPT: &str = include_str!("../../live-scan.js");

/// The barcode block above the form, two plain forms that need no
/// JavaScript: the photo of the barcode (`capture="environment"` opens the
/// rear camera on a phone; `data-submit-on-change` sends it as soon as it is
/// taken where `enhance.js` runs, and the button sends it elsewhere), and
/// the "Code-barres" field, for the digits typed by hand — a `POST`, since
/// the lookup writes in apps/api (#782).
///
/// Above them, « Scanner en direct » (#807, mock-up validated on
/// 2026-11-14): `hidden`, and revealed by `LIVE_SCAN_SCRIPT` where
/// `getUserMedia` exists. Its preview, its one `role="status"` region, its
/// « Arrêter » and its two notices (camera refused, scan not started) are
/// written here, hidden, for the script to show: the copy stays in one
/// place, and nothing of it is seen without the script. The reader is the
/// browser's `BarcodeDetector`, else the vendored one, whose two addresses
/// the block carries.
fn scan_block(scan_value: &str) -> String {
    format!(
        r#"<div class="scan">
<p><strong>{icon} Scanner le code-barres</strong><br/><span class="muted">Remplit le nom et propose une date de péremption.</span></p>
<div class="live" data-live-scan data-reader="{reader}" data-reader-wasm="{wasm}" hidden>
<button type="button" class="live-btn" data-live-start>{camera} Scanner en direct</button>
<p class="muted" data-live-hint>Visez le code avec la caméra arrière : la lecture se fait sur votre appareil, l'image n'est pas envoyée.</p>
<div class="cam" data-live-viewer hidden>
<video muted playsinline aria-label="Aperçu de la caméra"></video>
<div class="reticle" aria-hidden="true"></div>
<p class="overlay" data-live-wait hidden><span class="spin" aria-hidden="true"></span> En attente de la caméra…</p>
</div>
<p class="status" role="status" aria-live="polite" data-live-status><span data-icon="scan" hidden>{scan_icon}</span><span data-icon="ok" hidden>{check}</span><span data-live-text></span></p>
<button type="button" class="secondary stop" data-live-stop hidden>{close} Arrêter</button>
<div class="notice error" role="alert" data-live-denied hidden><p><strong>Caméra bloquée.</strong> Autorisez-la dans les réglages du navigateur pour ce site, puis réessayez. Sinon, photographiez le code ou saisissez-le ci-dessous.</p>
<button type="button" class="secondary" data-live-start>Réessayer</button></div>
<div class="notice warning" role="alert" data-live-failed hidden><p><strong>Le scan en direct n'a pas démarré.</strong> Aucune caméra utilisable, ou une autre application l'occupe. Photographiez le code ou saisissez-le ci-dessous.</p>
<button type="button" class="secondary" data-live-start>Réessayer</button></div>
</div>
<form method="post" action="/stocks/new/photo" enctype="multipart/form-data" class="card inline">
<label>Photographier le code <input type="file" name="photo" accept="image/*" capture="environment" required data-submit-on-change/></label>
<button type="submit" class="secondary">Scanner</button>
</form>
<form method="post" action="/stocks/new/scan" class="card inline">
<label>Code-barres <input type="text" name="scan" inputmode="numeric" autocomplete="off" value="{scan}"/></label>
<button type="submit" class="secondary">Chercher le produit</button>
</form>
<p class="muted">La photo est lue sur le serveur puis oubliée : elle n'est ni conservée ni transmise.</p>
</div>
{script}"#,
        icon = icon(Icon::Scan),
        reader = Vendored::BarcodeReaderScript.href(),
        wasm = Vendored::BarcodeReaderWasm.href(),
        camera = icon(Icon::Camera),
        scan_icon = icon(Icon::Scan),
        check = icon(Icon::Check),
        close = icon(Icon::Close),
        scan = html_escape(scan_value),
        script = Script::LiveScan.tag(),
    )
}

/// French copy for a failed photo scan (`?photo=`).
pub(crate) fn photo_error_message(code: &str) -> &'static str {
    match code {
        "unreadable" => "Aucun code-barres n'a pu être lu sur la photo : elle est peut-être floue, prise de trop loin, ou le code sort du cadre.",
        "too_large" => "La photo dépasse 12 Mo.",
        "not_an_image" => "Ce fichier n'est pas une photo lisible (JPEG ou PNG).",
        "busy" => "Trop d'envois en cours, merci de réessayer dans un instant.",
        _ => "L'envoi de la photo a échoué, merci de réessayer.",
    }
}

/// After a photo that gave no code: take it again, or type the digits —
/// either way the scan runs again. The manual article form is offered last,
/// not instead.
fn photo_retry_page(header: &str, code: &str) -> String {
    let body = format!(
        r#"<section class="card sheet">
<div class="page-header"><h1>Scanner un article</h1>{close}</div>
<p class="notice error">{message}</p>
<p>Reprenez la photo, ou tapez les chiffres imprimés sous les barres : le scan sera relancé.</p>
{scan}
<div class="links">
<a href="/stocks/new">Saisir l'article sans code-barres</a>
<a href="/stocks">Retour aux stocks</a>
</div>
</section>"#,
        close = icon_link("btn secondary", "/stocks", "Fermer", Icon::Close),
        message = html_escape(photo_error_message(code)),
        scan = scan_block(""),
    );
    shell_with_header(Width::Form, "Scanner un article", header, &body)
}

/// What sits between the barcode block and the form: a notice saying what
/// the scan found, and the attribution when Open Food Facts supplied data.
#[derive(Default)]
struct Intro {
    notice: Option<&'static str>,
    attribution: bool,
}

fn page(
    fam: &FamilyContext,
    form: &ItemForm,
    item_type: &TypeField,
    error: Option<&str>,
    scan_value: &str,
    intro: &Intro,
) -> String {
    let error_html = error
        .map(|e| format!(r#"<p class="notice error">{}</p>"#, html_escape(e)))
        .unwrap_or_default();
    let notice_html = intro
        .notice
        .map(|n| format!(r#"<p class="notice">{}</p>"#, html_escape(n)))
        .unwrap_or_default();
    let attribution = if intro.attribution {
        OFF_ATTRIBUTION
    } else {
        ""
    };
    // The type is proposed once the name is typed (#1138).
    let item_type = TypeField {
        propose: Some(Propose {
            group: fam.gid,
            from: "name",
        }),
        ..item_type.clone()
    };
    let fields = form_fields(
        &form.name,
        &type_field(&item_type),
        &form.category,
        &form.quantity,
        &form.unit,
        &form.reorder_threshold,
        &form.expires_on,
        &form.expires_on_origin,
        form.no_expiry.is_some(),
    );
    let barcode_html = if form.barcode.is_empty() {
        String::new()
    } else {
        format!(
            r#"<input type="hidden" name="barcode" value="{code}"/>
<p class="muted">Code-barres associé : {code}</p>"#,
            code = html_escape(&form.barcode),
        )
    };
    // The sheet of the mock-ups « Ajouter un produit » (#527): the family
    // over the title, the cross back to the list, the scan first, then the
    // form. Still a page and plain forms: nothing needs JavaScript.
    let body = format!(
        r#"<section class="card sheet">
<div class="page-header"><hgroup><p class="eyebrow">Dans le stock de {family}</p><h1>Ajouter un produit</h1></hgroup>{close}</div>
{error_html}
{scan}
<p class="or" aria-hidden="true">ou saisir</p>
{notice_html}
<form method="post" action="/stocks/new">
{fields}
{barcode_html}
<button type="submit">Ajouter l'article</button>
</form>
{picker}
{attribution}
</section>"#,
        family = html_escape(&fam.name),
        close = icon_link("btn secondary", "/stocks", "Fermer", Icon::Close),
        scan = scan_block(scan_value),
        picker = Script::TypePicker.tag(),
    );
    shell_with_header(Width::Form, "Ajouter un produit", &fam.header, &body)
}

/// What scanning an article already in stock adds to it, and the button's
/// label: one pack — its size as Open Food Facts gives it, « 400 g » on
/// an article counted in grams — when that size is read in the article's
/// own unit (any case; no conversion is guessed, a kilogram article does
/// not take 0,4), else one of the article's unit, « +1 » (arbitrage of
/// 2026-11-15, #807: « +1 » on 400 g made 401 g).
pub(crate) fn rescan_increment(unit: &str, pack_size: Option<&str>) -> (f64, String) {
    match pack_size.and_then(parse_pack_size) {
        Some(pack) if pack.unit.eq_ignore_ascii_case(unit.trim()) => (
            pack.quantity,
            format!("+{}", format_quantity(pack.quantity, unit)),
        ),
        _ => (1.0, "+1".to_string()),
    }
}

/// The quantity « +1 » or « +400 g » posts: `quantity + step`, which `f64`
/// does not keep exact (2,2 L + 1,1 L is 3.3000000000000003), rounded to the
/// thousandths `format_quantity` writes.
fn rescanned_quantity(quantity: f64, step: f64) -> String {
    fmt_num(((quantity + step) * 1000.0).round() / 1000.0)
}

/// "Déjà en stock" (#402): the family's article carrying the scanned code,
/// with "+1" — the quantity adjustment any member may make, through the
/// detail page's own route; one pack, « +400 g », when `pack_size` is read
/// in the article's unit (`rescan_increment`, #807) — and a way to create another article anyway,
/// which scans `raw`, the string as it came, again (a GS1 code's date then
/// reaches that form too) — by a `POST`, as every scan (#782). The date a
/// GS1 code carried is proposed when it comes sooner (`date_to_propose`,
/// #403).
fn already_in_stock_page(
    header: &str,
    item: &StockItemResponse,
    raw: &str,
    proposal: Option<NaiveDate>,
    may_edit: bool,
    pack_size: Option<&str>,
) -> String {
    let proposal_html = match proposal {
        None => String::new(),
        Some(date) => {
            let compared = match item.expires_on {
                Some(current) => format!(
                    ", plus proche que celle de l'article ({})",
                    fmt_date(current)
                ),
                None => " ; l'article n'en a pas".to_string(),
            };
            // Proposed, never written from here: the edit form opens with
            // it, and saving is the member's call.
            let action = if may_edit {
                format!(
                    r#"
<p><a href="/stocks/{id}/edit?expires_on={iso}">Mettre cette date sur l'article</a></p>"#,
                    id = item.id,
                    iso = date.format("%Y-%m-%d"),
                )
            } else {
                r#"
<p class="muted">Seuls le créateur de l'article et les administrateurs de la famille peuvent changer sa date.</p>"#
                    .to_string()
            };
            format!(
                r#"
<p>Date de péremption lue sur le code : <strong>{date}</strong>{compared}.</p>{action}"#,
                date = fmt_date(date),
                compared = html_escape(&compared),
            )
        }
    };
    let id = item.id;
    let (step, label) = rescan_increment(&item.unit, pack_size);
    let body = format!(
        r#"<h1>Déjà en stock</h1>
<p>Déjà en stock : <strong>{name}</strong> ({qty})</p>
<form method="post" action="/stocks/{id}/adjust" class="actions">
<input type="hidden" name="quantity" value="{next}"/>
<button type="submit">{label}</button>
</form>{proposal_html}
<form method="post" action="/stocks/new/scan" class="actions">
<input type="hidden" name="scan" value="{raw}"/>
<input type="hidden" name="other" value="1"/>
<button type="submit" class="secondary">Créer quand même un autre article</button>
</form>
<div class="links">
<a href="/stocks/{id}">Voir l'article</a>
<a href="/stocks">Retour aux stocks</a>
</div>"#,
        name = html_escape(&item.name),
        qty = html_escape(&format_quantity(item.quantity, &item.unit)),
        next = html_escape(&rescanned_quantity(item.quantity, step)),
        label = html_escape(&label),
        raw = html_escape(raw),
    );
    shell_with_header(Width::Form, "Déjà en stock", header, &body)
}

#[derive(serde::Deserialize, Default)]
pub struct NewQuery {
    /// A code to put in the "Code-barres" field, looked up only once the
    /// member sends it (#782).
    #[serde(default)]
    scan: String,
    /// Set after a photo that gave no code (`PhotoError::code`, `busy`,
    /// `failed`): the retry page.
    #[serde(default)]
    photo: Option<String>,
}

pub async fn get(
    CurrentUser(me): CurrentUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<NewQuery>,
) -> Response {
    let Some(fam) = family_context(&state, &headers, &me, "/stocks/new").await else {
        return Redirect::to("/groups/new").into_response();
    };
    if let Some(code) = query.photo.as_deref() {
        return Html(photo_retry_page(&fam.header, code)).into_response();
    }
    let types = family_types(&state, fam.gid, stocks_cookie(&headers).as_deref()).await;
    Html(empty_page(&fam, &query.scan, types)).into_response()
}

/// The article form, fresh (quantity 0), under the barcode block holding
/// `scan_value`; `types`, the type field's suggestions (`family_types`).
fn empty_page(fam: &FamilyContext, scan_value: &str, types: Vec<Found>) -> String {
    let form = ItemForm {
        quantity: "0".to_string(),
        ..Default::default()
    };
    let item_type = TypeField {
        suggestions: types,
        ..TypeField::default()
    };
    page(fam, &form, &item_type, None, scan_value, &Intro::default())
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
pub struct ScanForm {
    /// The scanned or typed code, as is.
    #[serde(default)]
    scan: String,
    /// Set by "Créer quand même un autre article": the form without the code.
    #[serde(default)]
    other: Option<String>,
}

/// `POST /stocks/new/scan` — the "Code-barres" field, and "Créer quand même
/// un autre article". A `POST`: apps/api's lookup writes (#782).
pub async fn scan(
    CurrentUser(me): CurrentUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<ScanForm>,
) -> Response {
    let Some(fam) = family_context(&state, &headers, &me, "/stocks/new").await else {
        return Redirect::to("/groups/new").into_response();
    };
    if form.scan.trim().is_empty() {
        let types = family_types(&state, fam.gid, stocks_cookie(&headers).as_deref()).await;
        return Html(empty_page(&fam, "", types)).into_response();
    }
    scanned(
        &state,
        &headers,
        &fam,
        me.user_id,
        &form.scan,
        form.other.is_some(),
    )
    .await
}

/// What the code stands for, and the page for it: the end of
/// `POST /stocks/new/scan` and of a photo that gave a code.
async fn scanned(
    state: &AppState,
    headers: &HeaderMap,
    fam: &FamilyContext,
    user_id: Uuid,
    raw: &str,
    other: bool,
) -> Response {
    let cookie = stocks_cookie(headers);
    let body = ScanRequest {
        raw: raw.to_string(),
    };
    let result = api_request_auth(
        state,
        reqwest::Method::POST,
        &format!("/groups/{}/stock-items/scan", fam.gid),
        cookie.as_deref(),
        Some(serde_json::to_value(&body).unwrap()),
    )
    .await;
    let types = family_types(state, fam.gid, cookie.as_deref()).await;
    let manual = |error: &str| {
        let form = ItemForm {
            quantity: "0".to_string(),
            ..Default::default()
        };
        Html(page(
            fam,
            &form,
            &typed(&form, types.clone()),
            Some(error_message(error)),
            raw,
            &Intro::default(),
        ))
        .into_response()
    };
    let scan = match result {
        Ok(resp) if resp.status == reqwest::StatusCode::OK => {
            match serde_json::from_value::<ScanResult>(resp.body) {
                Ok(scan) => scan,
                Err(_) => return manual("unavailable"),
            }
        }
        Ok(resp) if resp.status == reqwest::StatusCode::UNPROCESSABLE_ENTITY => {
            return manual("invalid_barcode")
        }
        Ok(resp) if resp.status == reqwest::StatusCode::FORBIDDEN => {
            return forbidden_page().into_response()
        }
        Ok(_) | Err(_) => return manual("unavailable"),
    };
    let Some(code) = scan.code.as_deref() else {
        return manual("invalid_barcode");
    };

    let existing = match scan.existing_item_id {
        Some(item_id) => fetch_item(state, cookie.as_deref(), fam.gid, item_id).await,
        None => None,
    };
    if let (Some(item), false) = (&existing, other) {
        // Only a date read on the code is worth proposing for an article
        // that has its own (apps/api gives no other for it anyway).
        let read = match proposed_date(&scan) {
            Some((on, DateOrigin::Code)) => Some(on),
            _ => None,
        };
        let proposal = date_to_propose(read, item.expires_on);
        let may_edit = can_modify(&fam.role, &fam.edit_min_role, item.created_by == user_id);
        return Html(already_in_stock_page(
            &fam.header,
            item,
            raw,
            proposal,
            may_edit,
            scan.existing_pack_size.as_deref(),
        ))
        .into_response();
    }

    let mut form = prefilled_form(code, scan.product.as_ref(), !other, proposed_date(&scan));
    // A code already in stock brings no product (apps/api does not ask Open
    // Food Facts for it): "another article anyway" starts from the name of
    // the article that carries it.
    if let (Some(item), true) = (&existing, form.name.is_empty()) {
        form.name = item.name.clone();
    }
    let notice = if other {
        "Cet article ne portera pas le code-barres : un seul article par code dans la famille."
    } else if scan.weighed {
        "Étiquette de pesée du magasin : elle ne désigne pas un produit référencé. Saisissez l'article à la main."
    } else if scan.product.is_some() {
        "Produit trouvé : vérifiez les champs avant d'ajouter l'article."
    } else {
        "Aucune fiche produit pour ce code : saisissez l'article à la main, le code-barres lui sera associé."
    };
    let intro = Intro {
        notice: Some(notice),
        attribution: scan.product.is_some(),
    };
    let item_type = TypeField {
        suggestions: types.clone(),
        ..scanned_field(&scan)
    };
    Html(page(fam, &form, &item_type, None, code, &intro)).into_response()
}

async fn fetch_item(
    state: &AppState,
    cookie: Option<&str>,
    gid: Uuid,
    item_id: Uuid,
) -> Option<StockItemResponse> {
    let resp = api_request_auth(
        state,
        reqwest::Method::GET,
        &format!("/groups/{gid}/stock-items/{item_id}"),
        cookie,
        None,
    )
    .await
    .ok()?;
    if resp.status != reqwest::StatusCode::OK {
        return None;
    }
    serde_json::from_value(resp.body).ok()
}

/// Where a photo that gave no code goes: the retry page.
pub(crate) fn photo_retry_url(error: &str) -> String {
    format!("/stocks/new?photo={error}")
}

/// `POST /stocks/new/photo` — the photo of a barcode, decoded in memory
/// (`photo::decode_photo`) and dropped with the request. Only the decoded
/// code (digits, or a GS1 2D code's text) leaves this handler, looked up
/// as the "Code-barres" field's (`scanned`) and answered with that page:
/// a redirect would carry it to a `GET`, which looks nothing up (#782).
pub async fn photo(
    CurrentUser(me): CurrentUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    let Some(fam) = family_context(&state, &headers, &me, "/stocks/new").await else {
        return Redirect::to("/groups/new").into_response();
    };
    // The photo is held in memory whole, like an attachment: same bound on
    // how many are held at once, per account and per process.
    let permit = match state.upload_gate.try_acquire(me.user_id) {
        Ok(permit) => permit,
        Err(busy) => {
            tracing::info!(?busy, "photo turned away");
            return Redirect::to(&photo_retry_url("busy")).into_response();
        }
    };

    let mut photo: Option<Vec<u8>> = None;
    loop {
        match multipart.next_field().await {
            Ok(Some(mut field)) => {
                if field.name() != Some("photo") || photo.is_some() {
                    continue;
                }
                let mut bytes = Vec::new();
                loop {
                    match field.chunk().await {
                        Ok(Some(chunk)) => {
                            if bytes.len() + chunk.len() > MAX_PHOTO_BYTES {
                                return Redirect::to(&photo_retry_url(PhotoError::TooLarge.code()))
                                    .into_response();
                            }
                            bytes.extend_from_slice(&chunk);
                        }
                        Ok(None) => break,
                        Err(_) => return Redirect::to(&photo_retry_url("failed")).into_response(),
                    }
                }
                photo = Some(bytes);
            }
            Ok(None) => break,
            Err(_) => return Redirect::to(&photo_retry_url("failed")).into_response(),
        }
    }
    let Some(bytes) = photo else {
        return Redirect::to(&photo_retry_url("failed")).into_response();
    };

    // At most `DECODE_PERMITS` decodes at once in the process: the upload
    // permit bounds the bodies held, not the working memory of decoding
    // them, many times larger. Waiting here holds the upload permit, so the
    // queue is bounded by the upload gate. The permit moves into the
    // blocking task and is released when the decode ends, even if the
    // client has gone.
    let Ok(decode_permit) = DECODES.acquire().await else {
        return service_unavailable_page().into_response();
    };
    // CPU-bound: off the async workers.
    let outcome = match tokio::task::spawn_blocking(move || {
        let _permit = decode_permit;
        decode_photo(&bytes)
    })
    .await
    {
        Ok(outcome) => outcome,
        Err(_) => return service_unavailable_page().into_response(),
    };
    // The photo is gone with the decode: the lookup need not hold its slot.
    drop(permit);
    match outcome {
        Ok(code) => scanned(&state, &headers, &fam, me.user_id, &code, false).await,
        Err(error) => Redirect::to(&photo_retry_url(error.code())).into_response(),
    }
}

pub async fn post(
    CurrentUser(me): CurrentUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<ItemForm>,
) -> Response {
    let Some(fam) = family_context(&state, &headers, &me, "/stocks/new").await else {
        return Redirect::to("/groups/new").into_response();
    };

    let cookie = stocks_cookie(&headers);
    let types = family_types(&state, fam.gid, cookie.as_deref()).await;
    let render_error = |code: &str| {
        Html(page(
            &fam,
            &form,
            &typed(&form, types.clone()),
            Some(error_message(code)),
            "",
            &Intro::default(),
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
    // The type is checked before anything is written (#1135): a name no
    // type bears comes back in error, with what a search for it found.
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
            return Html(page(&fam, &form, &item_type, None, "", &Intro::default()))
                .into_response();
        }
    };

    let category = {
        let c = form.category.trim();
        (!c.is_empty()).then(|| c.to_string())
    };
    let req = CreateStockItemRequest {
        name: form.name.trim().to_string(),
        category,
        quantity,
        unit: normalize_unit(&form.unit),
        reorder_threshold,
        expires_on,
        barcode: {
            let b = form.barcode.trim();
            (!b.is_empty()).then(|| b.to_string())
        },
    };

    let result = api_request_auth(
        &state,
        reqwest::Method::POST,
        &format!("/groups/{}/stock-items", fam.gid),
        cookie.as_deref(),
        Some(serde_json::to_value(&req).unwrap()),
    )
    .await;

    match result {
        Ok(resp) if resp.status == reqwest::StatusCode::CREATED => {
            let created = resp
                .body
                .get("id")
                .and_then(|id| id.as_str())
                .and_then(|id| id.parse::<Uuid>().ok());
            // The type, written as the link of the article's name (#903)
            // once the article exists; a link refused lands on the
            // article's page, which says why and offers to link it again.
            if let (Some(id), Some(tag)) = (created, item_tag) {
                let put = LinkOp::Put(tag);
                if let Err(code) =
                    apply_link(&state, fam.gid, cookie.as_deref(), &req.name, &put).await
                {
                    return Redirect::to(&format!("/stocks/{id}?error={code}")).into_response();
                }
            }
            let scanned = req.barcode.is_some();
            let recognized = match created {
                Some(id) if scanned => {
                    super::detail::fetch_ingredient(&state, fam.gid, id, cookie.as_deref())
                        .await
                        .map(|i| i.recognized)
                }
                _ => None,
            };
            Redirect::to(&created_target(created, scanned, recognized)).into_response()
        }
        Ok(resp) if resp.status == reqwest::StatusCode::BAD_REQUEST => {
            // The shared pre-validation should have caught these; map the
            // backend's exact code defensively if one slips through.
            let code = resp
                .body
                .get("error")
                .and_then(|e| e.as_str())
                .unwrap_or("unavailable");
            render_error(code)
        }
        Ok(resp) if resp.status == reqwest::StatusCode::CONFLICT => {
            // Another article of the family took the code since the scan.
            // The form comes back without it, so a second submission
            // creates this one plain, as the message says.
            let form = ItemForm {
                barcode: String::new(),
                ..form
            };
            Html(page(
                &fam,
                &form,
                &typed(&form, types),
                Some(error_message("barcode_already_in_stock")),
                "",
                &Intro::default(),
            ))
            .into_response()
        }
        Ok(resp) if resp.status == reqwest::StatusCode::FORBIDDEN => {
            forbidden_page().into_response()
        }
        Ok(_) | Err(_) => render_error("unavailable"),
    }
}

/// Where a created article lands (#904): a scanned one that no category
/// recognizes — `recognized`, as its page's API says it — on its page,
/// which asks which ingredient it is; any other on the list, as before.
pub(crate) fn created_target(
    created: Option<Uuid>,
    scanned: bool,
    recognized: Option<bool>,
) -> String {
    match created {
        Some(id) if scanned && recognized == Some(false) => {
            format!("/stocks/{id}?notice=item_created")
        }
        _ => "/stocks?notice=item_created".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn product(name: &str, quantity: Option<&str>) -> ScannedProduct {
        ScannedProduct {
            name: name.into(),
            quantity: quantity.map(Into::into),
            categories_tags: vec!["en:spreads".into()],
        }
    }

    #[test]
    fn the_place_list_offers_the_three_places_in_order() {
        assert_eq!(
            datalist("places", &PLACES),
            r#"<datalist id="places"><option value="Frigo"></option><option value="Placard"></option><option value="Congélateur"></option></datalist>"#
        );
    }

    #[test]
    fn the_unit_list_offers_every_unit_and_marks_the_default_only() {
        let html = datalist("units", &UNITS);
        assert_eq!(html.matches("<option ").count(), UNITS.len(), "{html}");
        assert_eq!(html.matches("data-note=").count(), 1, "{html}");
        assert!(
            html.contains(&format!(
                r#"<option value="{DEFAULT_UNIT}" data-note="défaut"></option>"#
            )),
            "{html}"
        );
        // Every unit, in the order of the list.
        let mut rest = html.as_str();
        for unit in UNITS {
            let at = rest
                .find(&format!(r#"value="{unit}""#))
                .unwrap_or_else(|| panic!("{unit} missing or out of order: {html}"));
            rest = &rest[at..];
        }
    }

    #[test]
    fn a_list_value_is_escaped() {
        let html = datalist("x", &[r#""><b>"#]);
        assert!(html.contains("&quot;&gt;&lt;b&gt;"), "{html}");
        assert!(!html.contains("<b>"), "{html}");
    }

    /// The `.combo` block of the field named `name` in `html`.
    fn combo_of<'a>(html: &'a str, name: &str) -> &'a str {
        let at = html
            .find(&format!(r#"name="{name}""#))
            .unwrap_or_else(|| panic!("{name}: {html}"));
        let start = html[..at].rfind(r#"<div class="combo">"#).unwrap();
        let end = start + html[start..].find("</ul></div>").unwrap();
        &html[start..end]
    }

    #[test]
    fn the_unit_and_the_place_each_get_a_button_that_opens_their_list() {
        let html = form_fields(
            "Riz",
            "",
            "Placard",
            "2",
            "kg",
            "",
            "",
            &DateOrigin::Member,
            false,
        );
        for (name, input_id, list, listbox, button, listbox_label) in [
            (
                "unit",
                "item-unit",
                "units",
                "units-list",
                "Voir les unités",
                "Unités",
            ),
            (
                "category",
                "item-category",
                "places",
                "places-list",
                "Voir les lieux",
                "Lieux",
            ),
        ] {
            let combo = combo_of(&html, name);
            // The field stays free text, still suggesting its datalist, and
            // its visible label names it through `for`.
            assert!(combo.contains(&format!(r#"id="{input_id}""#)), "{combo}");
            assert!(combo.contains(&format!(r#"list="{list}""#)), "{combo}");
            assert!(
                html.contains(&format!(r#"<label for="{input_id}">"#)),
                "{html}"
            );
            // A plain button, not a submit, hidden until the script shows
            // it: without JavaScript the page is what it was.
            assert!(combo.contains(r#"<button type="button""#), "{combo}");
            assert!(
                combo.contains(&format!(r#"aria-label="{button}""#)),
                "{combo}"
            );
            assert!(combo.contains(r#"aria-expanded="false""#), "{combo}");
            assert!(
                combo.contains(&format!(r#"aria-controls="{listbox}""#)),
                "{combo}"
            );
            assert!(combo.contains(" data-combo hidden>"), "{combo}");
            // What it controls is there, empty and hidden: the script fills
            // it from the datalist, the one source of the values.
            assert!(
                combo.contains(&format!(
                    r#"id="{listbox}" role="listbox" aria-label="{listbox_label}" hidden>"#
                )),
                "{combo}"
            );
            assert!(!combo.contains("<li"), "{combo}");
            assert!(
                html.contains(&format!(r#"<datalist id="{list}">"#)),
                "{html}"
            );
        }
        // The values typed come back into their fields.
        assert!(combo_of(&html, "unit").contains(r#"value="kg""#));
        assert!(combo_of(&html, "category").contains(r#"value="Placard""#));
    }

    #[test]
    fn the_script_opens_the_lists_the_markup_asks_for() {
        let script = crate::app::ENHANCE_SCRIPT;
        assert!(script.contains("[data-combo]"), "data-combo");
        assert!(script.contains("aria-expanded"));
        assert!(script.contains("data-note"));
    }

    #[test]
    fn the_label_carries_the_pack_size() {
        assert_eq!(
            product_label(&product("Nutella", Some("400 g"))),
            "Nutella (400 g)"
        );
    }

    #[test]
    fn a_product_without_a_pack_size_is_labelled_by_its_name() {
        assert_eq!(product_label(&product("Nutella", None)), "Nutella");
    }

    #[test]
    fn a_name_that_already_says_the_size_is_not_repeated() {
        assert_eq!(
            product_label(&product("Coca-Cola 33 cl", Some("33 cl"))),
            "Coca-Cola 33 cl"
        );
        // Compared without regard to case.
        assert_eq!(
            product_label(&product("Lait demi-écrémé 1L", Some("1l"))),
            "Lait demi-écrémé 1L"
        );
    }

    #[test]
    fn a_known_product_prefills_name_pack_size_and_the_code() {
        let form = prefilled_form(
            "3017620422003",
            Some(&product("Nutella", Some("400 g"))),
            true,
            None,
        );
        assert_eq!(form.name, "Nutella");
        assert_eq!(form.quantity, "400");
        assert_eq!(form.unit, "g");
        assert_eq!(form.barcode, "3017620422003");
        assert_eq!(form.category, "");
        assert_eq!(form.expires_on, "");
        assert_eq!(form.expires_on_origin, DateOrigin::Member);
    }

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn a_date_read_on_the_code_prefills_the_field_and_says_so() {
        let form = prefilled_form(
            "3017620422003",
            Some(&product("Nutella", None)),
            true,
            Some((day(2027, 1, 31), DateOrigin::Code)),
        );
        assert_eq!(form.expires_on, "2027-01-31");
        assert_eq!(form.expires_on_origin, DateOrigin::Code);
        // "Créer quand même un autre article" keeps it too: same product.
        let other = prefilled_form(
            "3017620422003",
            None,
            false,
            Some((day(2027, 1, 31), DateOrigin::Code)),
        );
        assert_eq!(other.expires_on, "2027-01-31");
    }

    fn scan_result(
        expires_on: Option<NaiveDate>,
        source: Option<ExpiresOnSource>,
        category: Option<&str>,
    ) -> ScanResult {
        ScanResult {
            code: Some("3033490001063".into()),
            weighed: false,
            product: None,
            existing_item_id: None,
            existing_pack_size: None,
            expires_on,
            expires_on_source: source,
            expires_on_category: category.map(Into::into),
            item_type: None,
            unmatched_category: None,
        }
    }

    #[test]
    fn the_scan_says_where_its_date_comes_from() {
        let on = day(2026, 10, 29);
        assert_eq!(
            proposed_date(&scan_result(Some(on), Some(ExpiresOnSource::Gs1), None)),
            Some((on, DateOrigin::Code))
        );
        assert_eq!(
            proposed_date(&scan_result(
                Some(on),
                Some(ExpiresOnSource::Category),
                Some("Yaourts")
            )),
            Some((on, DateOrigin::Category("Yaourts".into())))
        );
        assert_eq!(proposed_date(&scan_result(None, None, None)), None);
        // A date without a source would read as the member's own: none.
        assert_eq!(proposed_date(&scan_result(Some(on), None, None)), None);
    }

    #[test]
    fn a_category_date_prefills_the_field_and_names_the_category() {
        let form = prefilled_form(
            "3033490001063",
            Some(&product("Yaourt nature", None)),
            true,
            Some((day(2026, 10, 29), DateOrigin::Category("Yaourts".into()))),
        );
        assert_eq!(form.expires_on, "2026-10-29");
        let html = form_fields(
            "",
            "",
            "",
            "",
            "",
            "",
            &form.expires_on,
            &form.expires_on_origin,
            false,
        );
        let label = html.split("<label>Date de péremption").nth(1).unwrap();
        let label = label.split("</label>").next().unwrap();
        assert!(label.contains(r#"value="2026-10-29""#), "{label}");
        assert!(
            label.contains("Proposée d'après la catégorie « Yaourts »"),
            "{label}"
        );
        assert!(!label.contains("Lue sur le code"), "{label}");
        // A missing name still says where the date comes from.
        let unnamed = form_fields(
            "",
            "",
            "",
            "",
            "",
            "",
            "2026-10-29",
            &DateOrigin::Category(String::new()),
            false,
        );
        assert!(
            unnamed.contains("Proposée d'après la catégorie du produit"),
            "{unnamed}"
        );
        // The name is escaped like any text from Open Food Facts.
        let hostile = form_fields(
            "",
            "",
            "",
            "",
            "",
            "",
            "2026-10-29",
            &DateOrigin::Category("<b>".into()),
            false,
        );
        assert!(hostile.contains("« &lt;b&gt; »"), "{hostile}");
    }

    #[test]
    fn the_date_field_asks_for_its_shortcuts_without_carrying_them() {
        let html = form_fields("", "", "", "", "", "", "", &DateOrigin::Member, false);
        assert!(
            html.contains(
                r#"<input type="date" name="expires_on" value="" data-expiry-shortcuts/>"#
            ),
            "{html}"
        );
        // Put there by the script: no button in the date's own label, which
        // works without it.
        let date = html.split("<label>Date de péremption").nth(1).unwrap();
        let date = date.split("</label>").next().unwrap();
        assert!(!date.contains("<button"), "{date}");
        assert!(!html.contains("+1 sem."), "{html}");
        let script = crate::app::ENHANCE_SCRIPT;
        assert!(script.contains("input[data-expiry-shortcuts]"));
        for label in ["\"+3 j\"", "\"+1 sem.\"", "\"+1 mois\""] {
            assert!(script.contains(label), "{label}");
        }
    }

    #[test]
    fn the_date_field_carries_the_mention_only_when_read_on_the_code() {
        let read = form_fields(
            "Nutella",
            "",
            "",
            "1",
            "unité",
            "",
            "2027-01-31",
            &DateOrigin::Code,
            false,
        );
        assert!(read.contains(r#"value="2027-01-31""#), "{read}");
        // The mention sits in the date's own label, next to the field.
        let label = read.split("<label>Date de péremption").nth(1).unwrap();
        let label = label.split("</label>").next().unwrap();
        assert!(label.contains("Lue sur le code"), "{label}");
        let typed = form_fields(
            "Nutella",
            "",
            "",
            "1",
            "unité",
            "",
            "2027-01-31",
            &DateOrigin::Member,
            false,
        );
        assert!(!typed.contains("Lue sur le code"), "{typed}");
    }

    #[test]
    fn no_expiry_drops_whatever_date_came_with_it() {
        // Checked: no date, whatever the field held — typed, proposed by
        // the scan, or unreadable (#804).
        assert_eq!(chosen_expires_on(true, "2027-01-31"), Ok(None));
        assert_eq!(chosen_expires_on(true, ""), Ok(None));
        assert_eq!(chosen_expires_on(true, "31/01/2027"), Ok(None));
        // Unchecked: the field as before.
        assert_eq!(
            chosen_expires_on(false, "2027-01-31"),
            Ok(Some(day(2027, 1, 31)))
        );
        assert_eq!(chosen_expires_on(false, " "), Ok(None));
        assert_eq!(chosen_expires_on(false, "31/01/2027"), Err(()));
    }

    /// The `<label>` of the date in `html`.
    fn date_label(html: &str) -> &str {
        let label = html.split("<label>Date de péremption").nth(1).unwrap();
        label.split("</label>").next().unwrap()
    }

    const NO_EXPIRY_BOX: &str =
        r#"<label class="field inline"><input type="checkbox" name="no_expiry" value="1""#;

    #[test]
    fn the_no_expiry_box_sits_between_the_date_and_the_threshold() {
        let html = form_fields("", "", "", "", "", "", "", &DateOrigin::Member, false);
        let at = html.find(NO_EXPIRY_BOX).expect(&html);
        assert!(
            html[..at].contains("Date de péremption"),
            "after the date: {html}"
        );
        assert!(
            html[at..].contains("Seuil de réappro"),
            "before the threshold: {html}"
        );
        assert!(
            html.contains(&format!(
                "{NO_EXPIRY_BOX}/> Pas de date de péremption</label>"
            )),
            "unchecked: {html}"
        );
    }

    #[test]
    fn a_checked_box_comes_back_checked_with_the_field_still_usable() {
        let html = form_fields(
            "",
            "",
            "",
            "",
            "",
            "",
            "2026-10-29",
            &DateOrigin::Category("Yaourts".into()),
            true,
        );
        assert!(
            html.contains(&format!(
                "{NO_EXPIRY_BOX} checked/> Pas de date de péremption</label>"
            )),
            "{html}"
        );
        // The script disables the field; the server does not, so that
        // without JavaScript unchecking the box gives the field back.
        let label = date_label(&html);
        assert!(!label.contains("disabled"), "{label}");
        assert!(label.contains(r#"value="2026-10-29""#), "{label}");
        // No date is proposed when none is wanted (arbitrage of 2026-11-13).
        assert!(!label.contains("Proposée d'après"), "{label}");
    }

    #[test]
    fn the_script_can_hide_the_origin_of_the_date() {
        for origin in [DateOrigin::Code, DateOrigin::Category("Yaourts".into())] {
            let html = form_fields("", "", "", "", "", "", "2026-10-29", &origin, false);
            assert!(
                date_label(&html).contains(r#"<span class="muted" data-expiry-note>"#),
                "{html}"
            );
        }
        let script = crate::app::ENHANCE_SCRIPT;
        assert!(script.contains(r#"input[name="no_expiry"]"#));
        assert!(script.contains("[data-expiry-note]"));
    }

    /// #904: a scanned article no category recognizes lands on its page,
    /// which asks which ingredient it is; anything else, on the list.
    #[test]
    fn a_scanned_article_without_a_category_lands_on_its_page() {
        let id = Uuid::from_u128(5);
        assert_eq!(
            created_target(Some(id), true, Some(false)),
            format!("/stocks/{id}?notice=item_created")
        );
        for (scanned, recognized) in [
            (true, Some(true)),
            (true, None),
            (false, Some(false)),
            (false, None),
        ] {
            assert_eq!(
                created_target(Some(id), scanned, recognized),
                "/stocks?notice=item_created",
                "{scanned} {recognized:?}"
            );
        }
        assert_eq!(
            created_target(None, true, Some(false)),
            "/stocks?notice=item_created"
        );
    }

    #[test]
    fn a_sooner_date_or_a_first_date_is_proposed() {
        let read = Some(day(2027, 1, 31));
        assert_eq!(date_to_propose(read, Some(day(2027, 3, 1))), read);
        assert_eq!(date_to_propose(read, None), read);
        // Later, or the same: nothing to propose.
        assert_eq!(date_to_propose(read, Some(day(2027, 1, 31))), None);
        assert_eq!(date_to_propose(read, Some(day(2027, 1, 1))), None);
        // No date read: nothing either.
        assert_eq!(date_to_propose(None, Some(day(2027, 1, 1))), None);
        assert_eq!(date_to_propose(None, None), None);
    }

    fn item(expires_on: Option<NaiveDate>) -> StockItemResponse {
        serde_json::from_value(serde_json::json!({
            "id": Uuid::from_u128(5),
            "group_id": Uuid::nil(),
            "name": "Nutella",
            "category": null,
            "quantity": 2.0,
            "unit": "unité",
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

    #[test]
    fn already_in_stock_proposes_the_sooner_date_without_writing_it() {
        let html = already_in_stock_page(
            "",
            &item(Some(day(2027, 3, 1))),
            "3017620422003",
            Some(day(2027, 1, 31)),
            true,
            None,
        );
        assert!(html.contains("31/01/2027"), "{html}");
        assert!(html.contains("01/03/2027"), "{html}");
        // A link to the edit form, pre-filled: nothing is saved from here.
        let link = format!(
            r#"href="/stocks/{}/edit?expires_on=2027-01-31""#,
            Uuid::from_u128(5)
        );
        assert!(html.contains(&link), "{html}");
        // The "+1" stays.
        assert!(html.contains(">+1</button>"), "{html}");
    }

    #[test]
    fn a_member_who_may_not_edit_sees_the_date_without_the_link() {
        let html = already_in_stock_page(
            "",
            &item(None),
            "3017620422003",
            Some(day(2027, 1, 31)),
            false,
            None,
        );
        assert!(html.contains("31/01/2027"), "{html}");
        assert!(!html.contains("/edit?expires_on="), "{html}");
    }

    #[test]
    fn another_article_anyway_scans_the_same_string_again() {
        // The GS1 string as scanned, so that its date reaches the form; sent
        // by a POST, as every scan is (#782): a GET writes nothing.
        let html = already_in_stock_page(
            "",
            &item(None),
            "010301762042200310LOT\u{1d}17270131",
            None,
            true,
            None,
        );
        assert!(
            html.contains(r#"<form method="post" action="/stocks/new/scan""#),
            "{html}"
        );
        assert!(
            html.contains(
                "<input type=\"hidden\" name=\"scan\" value=\"010301762042200310LOT\u{1d}17270131\"/>"
            ),
            "{html}"
        );
        assert!(
            html.contains(r#"<input type="hidden" name="other" value="1"/>"#),
            "{html}"
        );
        assert!(
            html.contains(r#"<button type="submit" class="secondary">Créer quand même un autre article</button>"#),
            "{html}"
        );
        assert!(!html.contains("?scan="), "{html}");
        // Escaped like any value put back in the page.
        let html = already_in_stock_page("", &item(None), r#""><b>"#, None, true, None);
        assert!(
            html.contains(r#"name="scan" value="&quot;&gt;&lt;b&gt;""#),
            "{html}"
        );
    }

    /// The live scan's part of the barcode block: from its opening tag to
    /// the photo form, which follows it.
    fn live_part(html: &str) -> &str {
        let start = html
            .find(r#"<div class="live""#)
            .expect("no live scan block");
        let end = html
            .find(r#"<form method="post" action="/stocks/new/photo""#)
            .unwrap();
        assert!(start < end, "the live scan comes before the photo: {html}");
        &html[start..end]
    }

    #[test]
    fn the_live_scan_is_hidden_until_its_script_reveals_it() {
        // Without JavaScript, or without `getUserMedia`, the block is
        // today's: the script lifts `hidden` (mock-up, state 8).
        let html = scan_block("");
        let live = live_part(&html);
        let opening = &live[..live.find('>').unwrap() + 1];
        assert!(opening.contains(" hidden"), "{opening}");
        assert!(opening.contains("data-live-scan"), "{opening}");
        // The script follows the block it drives.
        assert!(html.trim_end().ends_with(&Script::LiveScan.tag()), "{html}");
        // The photo, the typed code and their note are still there.
        assert!(html.contains("Photographier le code"), "{html}");
        assert!(html
            .contains(r#"<button type="submit" class="secondary">Chercher le produit</button>"#));
        assert!(html.contains("La photo est lue sur le serveur puis oubliée"));
    }

    #[test]
    fn the_live_scan_points_at_the_vendored_reader() {
        let html = scan_block("");
        let live = live_part(&html);
        assert!(
            live.contains(&format!(
                r#"data-reader="{}""#,
                Vendored::BarcodeReaderScript.href()
            )),
            "{live}"
        );
        assert!(
            live.contains(&format!(
                r#"data-reader-wasm="{}""#,
                Vendored::BarcodeReaderWasm.href()
            )),
            "{live}"
        );
    }

    #[test]
    fn the_live_scan_is_named_announced_and_closable() {
        let html = scan_block("");
        let live = live_part(&html);
        // A button named by its text, its icon hidden from assistive tech.
        assert!(
            live.contains(&format!(
                r#"<button type="button" class="live-btn" data-live-start>{} Scanner en direct</button>"#,
                icon(Icon::Camera)
            )),
            "{live}"
        );
        assert!(
            live.contains("la lecture se fait sur votre appareil, l'image n'est pas envoyée"),
            "{live}"
        );
        assert!(
            live.contains(r#"<video muted playsinline aria-label="Aperçu de la caméra"></video>"#),
            "{live}"
        );
        // One polite live region for progress and result, errors as alerts.
        assert_eq!(
            live.matches(r#"role="status" aria-live="polite""#).count(),
            1,
            "{live}"
        );
        assert_eq!(live.matches(r#"role="status""#).count(), 1, "{live}");
        assert_eq!(live.matches(r#"role="alert""#).count(), 2, "{live}");
        assert!(live.contains("<strong>Caméra bloquée.</strong>"), "{live}");
        assert!(
            live.contains("<strong>Le scan en direct n'a pas démarré.</strong>"),
            "{live}"
        );
        assert_eq!(live.matches(">Réessayer</button>").count(), 2, "{live}");
        assert!(live.contains(" Arrêter</button>"), "{live}");
        // What only the script shows starts hidden.
        for hook in [
            "data-live-viewer",
            "data-live-stop",
            "data-live-denied",
            "data-live-failed",
            "data-live-wait",
        ] {
            let at = live
                .find(hook)
                .unwrap_or_else(|| panic!("no {hook}: {live}"));
            let tag_end = at + live[at..].find('>').unwrap();
            assert!(
                live[at..tag_end].contains(" hidden"),
                "{hook} is shown: {live}"
            );
        }
    }

    #[test]
    fn every_hook_the_live_scan_script_reads_is_in_the_markup() {
        let html = scan_block("");
        let mut hooks = 0;
        for piece in LIVE_SCAN_SCRIPT.split("[data-live-").skip(1) {
            let name = &piece[..piece.find(']').unwrap()];
            assert!(
                html.contains(&format!("data-live-{name}")),
                "data-live-{name}: {html}"
            );
            hooks += 1;
        }
        assert!(hooks >= 8, "{hooks}");
        for name in ["data-reader", "data-reader-wasm"] {
            assert!(LIVE_SCAN_SCRIPT.contains(&format!(r#""{name}""#)), "{name}");
        }
        // The code goes through the « Code-barres » form, the same POST.
        assert!(LIVE_SCAN_SCRIPT.contains(r#"form[action="/stocks/new/scan"]"#));
        assert!(LIVE_SCAN_SCRIPT.contains(r#"input[name="scan"]"#));
    }

    #[test]
    fn a_rescan_adds_one_pack_when_its_size_is_in_the_articles_unit() {
        // Arbitrage of 2026-11-15 (#807): « 400 g » scanned again on an
        // article of 400 g makes 800 g, not 401 g.
        assert_eq!(
            rescan_increment("g", Some("400 g")),
            (400.0, "+400 g".to_string())
        );
        assert_eq!(
            rescan_increment("g", Some("4 x 125 g")),
            (500.0, "+500 g".to_string())
        );
        assert_eq!(
            rescan_increment("L", Some("1,5 L")),
            (1.5, "+1,5 L".to_string())
        );
        // The unit written in another case is the same unit, shown as the
        // article writes it.
        assert_eq!(
            rescan_increment("mL", Some("250 ml")),
            (250.0, "+250 mL".to_string())
        );
    }

    #[test]
    fn a_rescan_posts_the_sum_rounded_to_thousandths() {
        // 2,2 L + 1,1 L posted « 3.3000000000000003 » (#807).
        assert_eq!(rescanned_quantity(2.2, 1.1), "3.3");
        assert_eq!(rescanned_quantity(0.1, 0.2), "0.3");
        assert_eq!(rescanned_quantity(400.0, 400.0), "800");
        assert_eq!(rescanned_quantity(1.0, 1.5), "2.5");
        assert_eq!(rescanned_quantity(0.125, 0.25), "0.375");
    }

    #[test]
    fn a_rescan_adds_one_when_the_pack_size_does_not_fit_the_unit() {
        // No size known (never cached, or none on the record).
        assert_eq!(rescan_increment("g", None), (1.0, "+1".to_string()));
        // A size in another unit: no conversion is guessed.
        assert_eq!(
            rescan_increment("kg", Some("400 g")),
            (1.0, "+1".to_string())
        );
        assert_eq!(
            rescan_increment("unité", Some("400 g")),
            (1.0, "+1".to_string())
        );
        // A size that is not read as a quantity.
        assert_eq!(
            rescan_increment("tranches", Some("6 tranches")),
            (1.0, "+1".to_string())
        );
    }

    #[test]
    fn already_in_stock_adds_the_pack_size_it_names() {
        let mut item = item(None);
        item.quantity = 400.0;
        item.unit = "g".into();
        let html = already_in_stock_page("", &item, "3017620422003", None, true, Some("400 g"));
        assert!(
            html.contains(r#"<input type="hidden" name="quantity" value="800"/>"#),
            "{html}"
        );
        assert!(
            html.contains(r#"<button type="submit">+400 g</button>"#),
            "{html}"
        );
        // Without a size that fits, one of the article's unit, as before.
        let html = already_in_stock_page("", &item, "3017620422003", None, true, None);
        assert!(
            html.contains(r#"<input type="hidden" name="quantity" value="401"/>"#),
            "{html}"
        );
        assert!(
            html.contains(r#"<button type="submit">+1</button>"#),
            "{html}"
        );
    }

    #[test]
    fn already_in_stock_writes_the_quantity_as_the_list_does() {
        // Two in the default unit: the bare number, as on the list (#527).
        let html = already_in_stock_page("", &item(None), "3017620422003", None, true, None);
        assert!(
            html.contains("Déjà en stock : <strong>Nutella</strong> (2)</p>"),
            "{html}"
        );
    }

    #[test]
    fn without_a_proposal_the_page_says_nothing_of_a_date() {
        let html = already_in_stock_page("", &item(None), "3017620422003", None, true, None);
        assert!(!html.contains("lue sur le code"), "{html}");
        assert!(!html.contains("/edit?expires_on="), "{html}");
    }

    #[test]
    fn a_read_pack_size_goes_to_the_quantity_and_the_unit_not_the_name() {
        for (size, quantity, unit) in [
            ("500 g", "500", "g"),
            ("2 x 75 g", "150", "g"),
            ("1,5 L", "1.5", "L"),
            ("33 cl", "33", "cl"),
        ] {
            let form = prefilled_form("1", Some(&product("Penne rigate", Some(size))), true, None);
            assert_eq!(form.name, "Penne rigate", "{size}");
            // A point: the value of an `<input type="number">`.
            assert_eq!(form.quantity, quantity, "{size}");
            assert_eq!(form.unit, unit, "{size}");
            assert_eq!(normalize_unit(&form.unit), form.unit, "{size}");
            // The fields stay editable: the values go into the form.
            let html = form_fields(
                &form.name,
                "",
                &form.category,
                &form.quantity,
                &form.unit,
                &form.reorder_threshold,
                &form.expires_on,
                &form.expires_on_origin,
                false,
            );
            assert!(
                html.contains(&format!(
                    r#"name="quantity" step="any" min="0" value="{quantity}""#
                )),
                "{size}"
            );
            assert!(html.contains(&format!(r#"value="{unit}""#)), "{size}");
        }
    }

    #[test]
    fn an_unread_pack_size_stays_in_the_name_with_one_unit() {
        for size in ["6 tranches", "12 oeufs", "Paquet familial"] {
            let form = prefilled_form("1", Some(&product("Jambon", Some(size))), true, None);
            assert_eq!(form.name, format!("Jambon ({size})"));
            assert_eq!(form.quantity, "1");
            assert_eq!(form.unit, "unité");
        }
        let form = prefilled_form("1", Some(&product("Jambon", None)), true, None);
        assert_eq!(form.name, "Jambon");
        assert_eq!(form.quantity, "1");
        assert_eq!(form.unit, "unité");
    }

    #[test]
    fn an_unknown_product_prefills_the_code_only() {
        let form = prefilled_form("2123456012347", None, true, None);
        assert_eq!(form.name, "");
        assert_eq!(form.quantity, "1");
        assert_eq!(form.unit, "unité");
        assert_eq!(form.barcode, "2123456012347");
    }

    #[test]
    fn another_article_anyway_leaves_the_code_out() {
        let form = prefilled_form(
            "3017620422003",
            Some(&product("Nutella", None)),
            false,
            None,
        );
        assert_eq!(form.name, "Nutella");
        assert_eq!(form.barcode, "");
    }

    #[test]
    fn the_scan_block_is_two_plain_forms() {
        let html = scan_block("3017620422003");
        // The photo: a multipart POST of one image, the rear camera asked.
        assert!(
            html.contains(
                r#"<form method="post" action="/stocks/new/photo" enctype="multipart/form-data""#
            ),
            "{html}"
        );
        assert!(
            html.contains(
                r#"<input type="file" name="photo" accept="image/*" capture="environment""#
            ),
            "{html}"
        );
        // The digits: a POST form whose field is named `scan` — the lookup
        // writes in apps/api, so no GET runs it (#782).
        assert!(
            html.contains(r#"<form method="post" action="/stocks/new/scan""#),
            "{html}"
        );
        assert!(!html.contains(r#"method="get""#), "{html}");
        assert!(html.contains(r#"name="scan""#), "{html}");
        assert!(html.contains(r#"value="3017620422003""#), "{html}");
        // No script but the live scan's (#807), which the forms do not need.
        assert_eq!(html.matches("<script").count(), 1, "{html}");
        assert!(html.contains(&Script::LiveScan.tag()), "{html}");
    }

    #[test]
    fn a_failed_photo_offers_both_ways_to_scan_again() {
        let html = photo_retry_page("", "unreadable");
        assert!(html.contains(photo_error_message("unreadable")), "{html}");
        assert!(html.contains(r#"action="/stocks/new/photo""#), "{html}");
        assert!(html.contains(r#"name="scan""#), "{html}");
        // The article form is not where a failed photo lands.
        assert!(!html.contains(r#"name="name""#), "{html}");
    }

    #[test]
    fn a_photo_without_a_code_goes_to_the_retry_page() {
        assert_eq!(
            photo_retry_url("unreadable"),
            "/stocks/new?photo=unreadable"
        );
        assert_eq!(photo_retry_url("busy"), "/stocks/new?photo=busy");
    }

    #[test]
    fn every_photo_error_has_its_own_message() {
        let generic = photo_error_message("anything-else");
        for code in [
            PhotoError::TooLarge.code(),
            PhotoError::NotAnImage.code(),
            PhotoError::NoBarcode.code(),
            "busy",
        ] {
            assert_ne!(photo_error_message(code), generic, "{code}");
        }
    }

    #[test]
    fn every_form_error_has_its_own_message() {
        let generic = error_message("anything-else");
        for err in [
            ItemFormError::NameRequired,
            ItemFormError::QuantityNegative,
            ItemFormError::QuantityTooLarge,
            ItemFormError::ThresholdNegative,
            ItemFormError::ThresholdTooLarge,
        ] {
            assert_ne!(error_message(form_error_code(err)), generic, "{err:?}");
        }
    }

    #[test]
    fn a_typed_nan_or_infinity_is_refused_before_the_api() {
        // `str::parse::<f64>` reads « nan » and « inf »: the shared guard
        // refuses them like a quantity above the bound (#649).
        for typed in ["nan", "inf", "1e10"] {
            let q = parse_quantity(typed).unwrap();
            assert_eq!(
                validate_item_form("Lait", q, None),
                Err(ItemFormError::QuantityTooLarge),
                "{typed}"
            );
        }
    }

    #[test]
    fn a_typed_value_is_escaped_back_into_the_field() {
        let html = scan_block(r#""><script>x</script>"#);
        assert!(!html.contains("<script>x"), "{html}");
        assert!(html.contains("&quot;&gt;&lt;script&gt;"), "{html}");
    }
}

/// `POST /stocks/new/photo` through the real router, against a stand-in
/// for apps/api that knows the session and one group.
#[cfg(test)]
mod photo_route_tests {
    use std::time::Duration;

    use axum::body::Body;
    use axum::http::{header, HeaderMap, Method, Request, StatusCode};
    use axum::response::IntoResponse;
    use axum::routing::get;
    use axum::{Json, Router};
    use manage_our_home_http_guard::{BodyReadLimits, UploadGate};
    use tower::ServiceExt;
    use uuid::Uuid;

    use crate::state::AppState;

    const BOUNDARY: &str = "----manageourhomephotoboundary";

    async fn fake_api() -> String {
        let app = Router::new()
            .route(
                "/auth/me",
                get(|headers: HeaderMap| async move {
                    if headers.get(header::COOKIE).is_none() {
                        return StatusCode::UNAUTHORIZED.into_response();
                    }
                    Json(serde_json::json!({
                        "user_id": Uuid::from_u128(7),
                        "email": "membre@example.test",
                        "display_name": "Membre",
                        "email_verified": true,
                    }))
                    .into_response()
                }),
            )
            .route(
                "/groups",
                get(|| async {
                    Json(serde_json::json!([{
                        "group_id": Uuid::nil(),
                        "name": "Foyer",
                        "role": "owner",
                    }]))
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{addr}")
    }

    /// A multipart body whose one `photo` field is `size` bytes: a PNG
    /// signature, then zeros — no image, so a body read whole ends on
    /// `not_an_image`, and one cut short on `failed`.
    fn photo_of_size(size: usize) -> Body {
        let mut body = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"photo\"; filename=\"photo.png\"\r\nContent-Type: image/png\r\n\r\n"
        )
        .into_bytes();
        let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
        file.resize(size, 0);
        body.extend_from_slice(&file);
        body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
        Body::from(body)
    }

    async fn post_photo(size: usize) -> (StatusCode, String) {
        let router = crate::build_router(AppState {
            http: reqwest::Client::new(),
            api_internal_base_url: fake_api().await,
            api_public_base_url: "/api".into(),
            body_read_limits: BodyReadLimits::PRODUCTION,
            upload_gate: UploadGate::new(8, 2),
            shutdown: manage_our_home_http_guard::Shutdown::new(),
        });
        let request = Request::builder()
            .method(Method::POST)
            .uri("/stocks/new/photo")
            .header(header::COOKIE, "session=x")
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(photo_of_size(size))
            .unwrap();
        let response = tokio::time::timeout(Duration::from_secs(20), router.oneshot(request))
            .await
            .expect("an answer within 20 s")
            .unwrap();
        let location = response
            .headers()
            .get(header::LOCATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_string();
        (response.status(), location)
    }

    /// The route reads past axum's 2 MiB default, which would cut a phone's
    /// photo into `failed` (the failure #243 fixed for the attachments).
    #[tokio::test]
    async fn a_photo_over_two_mib_is_read_whole() {
        let (status, location) = post_photo(5 * 1024 * 1024).await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        assert_eq!(location, "/stocks/new?photo=not_an_image");
    }

    #[tokio::test]
    async fn a_photo_over_the_cap_is_too_large() {
        let (status, location) = post_photo(super::MAX_PHOTO_BYTES + 1).await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        assert_eq!(location, "/stocks/new?photo=too_large");
    }
}
