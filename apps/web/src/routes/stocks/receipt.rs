//! `/stocks/receipt` (#1043): « Importer un ticket ». A till receipt chosen
//! as a file (PDF, PNG, JPEG, WebP) or taken as a photo
//! (`capture="environment"`), sent on to apps/api, which reads it
//! (`POST /groups/:id/receipts`, #1040) and proposes its articles as stock
//! lines. Nothing is written to the stock or the budget here: the lines
//! read are shown for review (`read_page`), the import is the next screen's
//! (#1044).
//!
//! A plain multipart form: it works without JavaScript. Where
//! `Script::ReceiptImport` runs, the file is checked on the device before
//! it is sent (type, size), an image is previewed, the budget's choices
//! show only once their box is ticked, and the page says the reading is
//! under way. Its copy is all written here, on the markup.
//!
//! The file is checked here too, before it is sent on (`check_file`): by
//! its first bytes (`sniff`), and against the attachments'
//! cap (`MAX_ATTACHMENT_SIZE_BYTES`, 20 Mo). apps/api stays the authority.
//!
//! « Importer aussi dans le budget », with a default category and payer,
//! is offered only to a member who reaches the family's budget (#865):
//! apps/api would refuse the import of the others' (#1041).

use axum::extract::multipart::MultipartError;
use axum::extract::{Multipart, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use manage_our_home_shared::dto::budget::{BudgetCategory, BudgetCategoryList};
use manage_our_home_shared::dto::groups::GroupMember;
use manage_our_home_shared::dto::receipts::ReceiptAnalysis;
use manage_our_home_shared::validation::agenda::MAX_ATTACHMENT_SIZE_BYTES;
use manage_our_home_shared::validation::budget::format_euros;
use manage_our_home_shared::validation::stocks::format_quantity;
use uuid::Uuid;

use crate::app::{html_escape, shell_with_header, Width};
use crate::assets::Script;
use crate::icons::{icon, icon_link, Icon};
use crate::layout::CurrentUser;
use crate::routes::budget::new::{payer_picks, titled_category_picks};
use crate::routes::groups::members::fetch_group_detail;
use crate::state::{api_request_auth, AppState};

use super::{family_context, fmt_date, stocks_cookie, FamilyContext};

/// What a receipt file is, by its first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReceiptKind {
    Pdf,
    Png,
    Jpeg,
    Webp,
}

impl ReceiptKind {
    fn mime(self) -> &'static str {
        match self {
            ReceiptKind::Pdf => "application/pdf",
            ReceiptKind::Png => "image/png",
            ReceiptKind::Jpeg => "image/jpeg",
            ReceiptKind::Webp => "image/webp",
        }
    }
}

/// Why a file is refused before it is sent on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileError {
    /// No file, or an empty one.
    Missing,
    UnsupportedType,
    /// Over `MAX_ATTACHMENT_SIZE_BYTES`.
    TooLarge,
}

/// The type of a receipt file by its signature: `%PDF`, the PNG signature,
/// a JPEG's SOI and first marker, a RIFF container of WebP. Its name and
/// the type the browser declares are not looked at: a phone's photo may
/// come without either. apps/api sniffs on its own
/// (`receipts::ocr::receipt_type`, through the `infer` crate), more loosely:
/// the first four bytes of the PNG signature, the `WEBP` mark without the
/// `RIFF` before it. It keeps the last word.
pub(crate) fn sniff(bytes: &[u8]) -> Option<ReceiptKind> {
    if bytes.starts_with(b"%PDF") {
        Some(ReceiptKind::Pdf)
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(ReceiptKind::Png)
    } else if bytes.starts_with(b"\xFF\xD8\xFF") {
        Some(ReceiptKind::Jpeg)
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some(ReceiptKind::Webp)
    } else {
        None
    }
}

/// A receipt file as it is about to be sent on: not empty, within the
/// attachments' cap, of one of the four types.
pub(crate) fn check_file(bytes: &[u8]) -> Result<ReceiptKind, FileError> {
    if bytes.is_empty() {
        return Err(FileError::Missing);
    }
    if bytes.len() as u64 > MAX_ATTACHMENT_SIZE_BYTES {
        return Err(FileError::TooLarge);
    }
    sniff(bytes).ok_or(FileError::UnsupportedType)
}

const MIB: u64 = 1024 * 1024;

/// A size in whole « Mo » (MiB, as the cap is counted), rounded up: a file
/// just over 20 Mo never reads « 20 Mo ».
pub(crate) fn size_in_mo(bytes: u64) -> u64 {
    bytes.div_ceil(MIB).max(1)
}

/// What the page says when a file could not be read, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReadError {
    /// « Lire le ticket » with no file.
    Missing,
    UnsupportedType,
    /// `declared`: the request's `Content-Length`, the file and its
    /// framing, when the browser gave one.
    TooLarge {
        declared: Option<u64>,
    },
    /// apps/api read no text from it.
    Unreadable,
    Encrypted,
    TooManyPages,
    /// Read, but no article found on it.
    NoArticle,
    /// The member's readings for the hour are spent (429).
    TooMany,
    /// Another reading, or too many uploads, under way (503).
    Busy,
    Unavailable,
}

/// apps/api's refusal of a receipt (`receipts::routes::refusal`), by its
/// status and error code.
pub(crate) fn api_error(status: u16, code: &str) -> ReadError {
    match (status, code) {
        (400, "unsupported_file_type") => ReadError::UnsupportedType,
        (400, "missing_file") => ReadError::Missing,
        (413, _) => ReadError::TooLarge { declared: None },
        (422, "encrypted_pdf") => ReadError::Encrypted,
        (422, "too_many_pages") => ReadError::TooManyPages,
        (422, _) => ReadError::Unreadable,
        (429, _) => ReadError::TooMany,
        (503, "ocr_busy" | "uploads_busy") => ReadError::Busy,
        _ => ReadError::Unavailable,
    }
}

/// The message for a file over the cap, `size` standing for its size in
/// Mo. `Script::ReceiptImport` fills in the size it reads on the device.
fn too_large_message(size: Option<&str>) -> String {
    let cap = MAX_ATTACHMENT_SIZE_BYTES / MIB;
    let advice = "Choisissez-en un plus léger, ou photographiez le ticket.";
    match size {
        Some(size) => {
            format!("Ce fichier fait {size} Mo : au-delà de {cap} Mo, il est refusé. {advice}")
        }
        None => format!("Ce fichier dépasse {cap} Mo : il est refusé. {advice}"),
    }
}

/// The French copy of each state. A declared size is quoted only when it
/// is over the cap: under it, it is not the file's.
pub(crate) fn error_message(error: ReadError) -> String {
    match error {
        ReadError::Missing => {
            "Choisissez un fichier, ou photographiez le ticket, avant de le lire.".to_string()
        }
        ReadError::UnsupportedType => "Ce type de fichier n'est pas pris en charge. \
             Choisissez un PDF, un PNG, un JPEG ou un WebP."
            .to_string(),
        ReadError::TooLarge { declared } => match declared {
            Some(bytes) if bytes > MAX_ATTACHMENT_SIZE_BYTES => {
                too_large_message(Some(&size_in_mo(bytes).to_string()))
            }
            _ => too_large_message(None),
        },
        ReadError::Unreadable => "Le ticket n'a pas pu être lu : la photo est peut-être floue, \
             coupée ou trop sombre. Reprenez-la bien à plat, ou choisissez un autre fichier."
            .to_string(),
        ReadError::Encrypted => "Ce PDF est protégé : il ne peut pas être lu. \
             Choisissez un PDF sans mot de passe, ou photographiez le ticket."
            .to_string(),
        ReadError::TooManyPages => "Ce PDF a trop de pages pour un ticket de caisse. \
             Choisissez le fichier du seul ticket."
            .to_string(),
        ReadError::NoArticle => "Aucun article reconnu sur ce ticket. Vérifiez que le fichier \
             montre les lignes d'achat, pas seulement le total."
            .to_string(),
        ReadError::TooMany => "Vous avez lu beaucoup de tickets en une heure : \
             réessayez un peu plus tard."
            .to_string(),
        ReadError::Busy => "Un autre ticket est en cours de lecture : \
             réessayez dans quelques secondes."
            .to_string(),
        ReadError::Unavailable => {
            "Service momentanément indisponible, merci de réessayer.".to_string()
        }
    }
}

/// Whether the page offers to add the articles by hand: when the ticket
/// itself gave nothing.
pub(crate) fn offers_manual_entry(error: ReadError) -> bool {
    matches!(error, ReadError::Unreadable | ReadError::NoArticle)
}

/// « Importer aussi dans le budget » and its defaults, carried to the
/// review of the lines (#1044).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct BudgetChoices {
    pub to_budget: bool,
    /// `None`: « Sans catégorie ».
    pub category: Option<Uuid>,
    /// `None`: « Personne ».
    pub paid_by: Option<Uuid>,
}

/// The budget's fields as posted. A member who does not reach the budget
/// gets none of it, whatever was posted: the box was not drawn for them.
/// An empty or malformed id is « Sans catégorie », « Personne ».
pub(crate) fn budget_choices(
    reaches_budget: bool,
    to_budget: Option<&str>,
    category: Option<&str>,
    paid_by: Option<&str>,
) -> BudgetChoices {
    if !reaches_budget {
        return BudgetChoices::default();
    }
    let id = |v: Option<&str>| v.and_then(|v| Uuid::parse_str(v.trim()).ok());
    BudgetChoices {
        to_budget: to_budget.is_some(),
        category: id(category),
        paid_by: id(paid_by),
    }
}

/// What the budget's pills offer, each `None` when it could not be loaded.
struct BudgetOptions {
    categories: Option<Vec<BudgetCategory>>,
    members: Option<Vec<GroupMember>>,
}

async fn budget_options(state: &AppState, gid: Uuid, cookie: Option<&str>) -> BudgetOptions {
    let categories = match api_request_auth(
        state,
        reqwest::Method::GET,
        &format!("/groups/{gid}/budget-categories"),
        cookie,
        None,
    )
    .await
    {
        Ok(resp) if resp.status == reqwest::StatusCode::OK => {
            serde_json::from_value::<BudgetCategoryList>(resp.body)
                .ok()
                .map(|l| l.categories)
        }
        _ => None,
    };
    // A family always has a member: an empty roster is one not read.
    let members = fetch_group_detail(state, cookie, gid)
        .await
        .ok()
        .flatten()
        .map(|g| g.members)
        .filter(|m| !m.is_empty());
    BudgetOptions {
        categories,
        members,
    }
}

/// The types the file field offers; the photo's takes any picture, the
/// camera's.
const ACCEPT: &str = "application/pdf,image/png,image/jpeg,image/webp";

/// The budget's box and, under it, its defaults. Without JavaScript the
/// defaults are always shown; `Script::ReceiptImport` hides them while the
/// box is unticked.
fn budget_block(choices: &BudgetChoices, options: &BudgetOptions) -> String {
    format!(
        r#"<label class="field inline"><input type="checkbox" name="to_budget" value="1" data-receipt-budget{checked}/> Importer aussi dans le budget</label>
<p class="muted">Une dépense par article, à la date du ticket. Le ticket est alors conservé comme justificatif ; sans cette case, il est supprimé après l'import.</p>
<div data-receipt-budget-options>
{categories}
{payers}
</div>"#,
        checked = if choices.to_budget { " checked" } else { "" },
        categories = titled_category_picks(
            options.categories.as_deref(),
            choices.category,
            "Catégorie du budget par défaut",
        ),
        payers = payer_picks(options.members.as_deref(), choices.paid_by),
    )
}

/// The import screen: empty, or after a refusal (`error`), the budget's
/// choices as they were posted.
fn form_page(
    fam: &FamilyContext,
    choices: &BudgetChoices,
    options: Option<&BudgetOptions>,
    error: Option<ReadError>,
) -> String {
    let error_html = match error {
        Some(e) => format!(
            r#"<p class="notice error" role="alert" data-receipt-error>{message}{manual}</p>"#,
            message = html_escape(&error_message(e)),
            manual = if offers_manual_entry(e) {
                r#"<br/><a href="/stocks/new">Ajouter les produits à la main</a>"#
            } else {
                ""
            },
        ),
        // Filled by the script when it refuses a file on the device.
        None => r#"<p class="notice error" role="alert" data-receipt-error hidden></p>"#.into(),
    };
    let budget = match options {
        Some(options) if fam.reaches_budget => budget_block(choices, options),
        _ => String::new(),
    };
    let body = format!(
        r#"<section class="card sheet">
<div class="page-header"><hgroup><p class="eyebrow">Dans le stock de {family}</p><h1>Importer un ticket</h1></hgroup>{close}</div>
{error_html}
<form method="post" action="/stocks/receipt" enctype="multipart/form-data" data-receipt data-max-bytes="{max}" data-message-type="{message_type}" data-message-size="{message_size}" data-reading="Lecture du ticket en cours, quelques secondes…">
<div class="scan">
<p><strong>{document} Lire un ticket de caisse</strong></p>
<p class="muted">Les articles, les quantités et les prix sont lus pour vous ; vous les vérifiez à l'écran suivant, rien n'entre en stock avant.</p>
<label>Choisir un fichier <input type="file" name="file" accept="{ACCEPT}" aria-describedby="receipt-hint"/></label>
<p class="or" aria-hidden="true">ou</p>
<label>Photographier le ticket <input type="file" name="photo" accept="image/*" capture="environment" aria-describedby="receipt-hint"/></label>
<p class="muted" id="receipt-hint">PDF, PNG, JPEG ou WebP, {cap} Mo au plus. Le ticket est lu sur le serveur, sans service extérieur.</p>
<ul class="gallery" aria-label="Fichier choisi" data-receipt-preview hidden><li><span class="thumb">{document}<span class="kind"></span></span></li></ul>
<p class="status" role="status" data-receipt-file data-receipt-preview hidden></p>
<button type="button" class="secondary sm" data-receipt-clear data-receipt-preview hidden>Retirer le fichier</button>
</div>
{budget}
<p class="status sr-only" role="status" aria-live="polite" data-busy-status data-receipt-status></p>
<button type="submit" data-busy-label="Lire le ticket">Lire le ticket</button>
</form>
</section>
{script}"#,
        family = html_escape(&fam.name),
        close = icon_link("btn secondary", "/stocks", "Fermer", Icon::Close),
        max = MAX_ATTACHMENT_SIZE_BYTES,
        message_type = html_escape(&error_message(ReadError::UnsupportedType)),
        message_size = html_escape(&too_large_message(Some("{size}"))),
        document = icon(Icon::Document),
        cap = MAX_ATTACHMENT_SIZE_BYTES / MIB,
        script = Script::ReceiptImport.tag(),
    );
    shell_with_header(Width::Form, "Importer un ticket", &fam.header, &body)
}

/// The lines read, for review. The correction of each line and the import
/// are the next screen's (#1044): until then the lines are listed as read,
/// and nothing is written.
fn read_page(fam: &FamilyContext, analysis: &ReceiptAnalysis, choices: &BudgetChoices) -> String {
    let mut eyebrow = Vec::new();
    if let Some(date) = analysis.purchased_on {
        eyebrow.push(format!("Ticket du {}", fmt_date(date)));
    }
    if let Some(store) = analysis.store.as_deref().filter(|s| !s.trim().is_empty()) {
        eyebrow.push(html_escape(store.trim()));
    }
    let eyebrow = if eyebrow.is_empty() {
        "Ticket lu".to_string()
    } else {
        eyebrow.join(" · ")
    };
    let count = analysis.lines.len();
    let lines: String = analysis
        .lines
        .iter()
        .map(|l| {
            format!(
                r#"<li class="list-row"><span class="what"><strong>{name}</strong><span class="muted">{quantity}</span></span><span>{price}</span></li>"#,
                name = html_escape(&l.name),
                quantity = html_escape(&format_quantity(l.quantity, &l.unit)),
                price = format_euros(l.price_cents as f64 / 100.0),
            )
        })
        .collect();
    let body = format!(
        r#"<section class="card sheet">
<div class="page-header"><hgroup><p class="eyebrow">{eyebrow}</p><h1>Vérifier le ticket</h1></hgroup>{close}</div>
<p class="muted">{count} {noun} lue{s}.</p>
<ul class="list">{lines}</ul>
<p class="notice">La correction de ces lignes et leur import ne sont pas encore disponibles : rien n'a été ajouté au stock{budget}.</p>
<p><a class="btn secondary" href="/stocks">Retour aux stocks</a></p>
</section>"#,
        close = icon_link("btn secondary", "/stocks", "Fermer", Icon::Close),
        noun = if count > 1 { "lignes" } else { "ligne" },
        s = if count > 1 { "s" } else { "" },
        budget = if choices.to_budget {
            " ni au budget"
        } else {
            ""
        },
    );
    shell_with_header(Width::Form, "Vérifier le ticket", &fam.header, &body)
}

/// `GET /stocks/receipt`: the empty screen. The default payer is the
/// member, as for a new expense.
pub async fn get(
    CurrentUser(me): CurrentUser,
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    let Some(fam) = family_context(&state, &headers, &me, "/stocks/receipt").await else {
        return Redirect::to("/groups/new").into_response();
    };
    let options = if fam.reaches_budget {
        Some(budget_options(&state, fam.gid, stocks_cookie(&headers).as_deref()).await)
    } else {
        None
    };
    let choices = BudgetChoices {
        paid_by: Some(me.user_id),
        ..BudgetChoices::default()
    };
    Html(form_page(&fam, &choices, options.as_ref(), None)).into_response()
}

/// The fields of the posted form.
#[derive(Default)]
struct Posted {
    /// The first file chosen of the two fields, `file` then `photo`.
    file: Option<Vec<u8>>,
    filename: Option<String>,
    /// A file field went over the cap: what it held was dropped.
    too_large: bool,
    to_budget: Option<String>,
    category: Option<String>,
    paid_by: Option<String>,
}

/// Whether a failed read of the form is the file's size: it had already
/// gone over the cap, or the body went over the route's limit, which axum
/// reports as a 413 (apps/api's `receipts::routes::multipart_error` reads
/// it the same way).
fn cut_for_size(over_cap: bool, error: &MultipartError) -> bool {
    over_cap || error.status() == StatusCode::PAYLOAD_TOO_LARGE
}

/// Reads the form. A file over the cap is read on and dropped, so that the
/// fields after it are read too, up to the route's body limit. Past that
/// limit, or with a declared `Content-Length` already past it, the read
/// stops where it is: the fields not reached are not known.
async fn read_form(multipart: &mut Multipart) -> Result<Posted, ()> {
    let mut posted = Posted::default();
    loop {
        let mut field = match multipart.next_field().await {
            Ok(Some(field)) => field,
            Ok(None) => return Ok(posted),
            Err(e) if cut_for_size(posted.too_large, &e) => {
                posted.too_large = true;
                return Ok(posted);
            }
            Err(_) => return Err(()),
        };
        match field.name() {
            Some("file" | "photo") => {
                // One file is sent on: a second one is not read.
                if posted.file.is_some() || posted.too_large {
                    continue;
                }
                let filename = field.file_name().map(str::to_string);
                let mut bytes = Vec::new();
                let mut over = false;
                loop {
                    match field.chunk().await {
                        Ok(Some(chunk)) => {
                            if over {
                                continue;
                            }
                            if (bytes.len() + chunk.len()) as u64 > MAX_ATTACHMENT_SIZE_BYTES {
                                over = true;
                                bytes = Vec::new();
                            } else {
                                bytes.extend_from_slice(&chunk);
                            }
                        }
                        Ok(None) => break,
                        Err(e) if cut_for_size(over, &e) => {
                            posted.too_large = true;
                            return Ok(posted);
                        }
                        Err(_) => return Err(()),
                    }
                }
                if over {
                    posted.too_large = true;
                } else if !bytes.is_empty() {
                    posted.file = Some(bytes);
                    posted.filename = filename;
                }
            }
            Some("to_budget") => posted.to_budget = field.text().await.ok(),
            Some("category_id") => posted.category = field.text().await.ok(),
            Some("paid_by") => posted.paid_by = field.text().await.ok(),
            _ => {}
        }
    }
}

/// `POST /stocks/receipt`: the file checked, then sent on to apps/api,
/// which reads it. Read, its lines are shown (`read_page`); refused, the
/// screen comes back with why, the budget's choices kept.
pub async fn post(
    CurrentUser(me): CurrentUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Response {
    let Some(fam) = family_context(&state, &headers, &me, "/stocks/receipt").await else {
        return Redirect::to("/groups/new").into_response();
    };
    let cookie = stocks_cookie(&headers);
    let refused = |choices: BudgetChoices, error: ReadError| {
        refused_page(&state, &fam, cookie.as_deref(), choices, error)
    };

    // Before a byte of the body (#219): the file is held whole, through
    // the read and the relay.
    let upload_permit = match state.upload_gate.try_acquire(me.user_id) {
        Ok(permit) => permit,
        Err(busy) => {
            tracing::info!(?busy, "receipt turned away");
            let choices = BudgetChoices {
                paid_by: Some(me.user_id),
                ..BudgetChoices::default()
            };
            return refused(choices, ReadError::Busy).await;
        }
    };
    let posted = match read_form(&mut multipart).await {
        Ok(posted) => posted,
        Err(()) => return refused(BudgetChoices::default(), ReadError::Unavailable).await,
    };
    let choices = if posted.too_large
        && posted.to_budget.is_none()
        && posted.category.is_none()
        && posted.paid_by.is_none()
    {
        // The read stopped before the budget's fields: the screen's own
        // defaults, as on `get`, not « Personne ».
        BudgetChoices {
            paid_by: Some(me.user_id),
            ..BudgetChoices::default()
        }
    } else {
        budget_choices(
            fam.reaches_budget,
            posted.to_budget.as_deref(),
            posted.category.as_deref(),
            posted.paid_by.as_deref(),
        )
    };
    if posted.too_large {
        let declared = headers
            .get(axum::http::header::CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok());
        return refused(choices, ReadError::TooLarge { declared }).await;
    }
    let bytes = posted.file.unwrap_or_default();
    let kind = match check_file(&bytes) {
        Ok(kind) => kind,
        Err(FileError::Missing) => return refused(choices, ReadError::Missing).await,
        Err(FileError::UnsupportedType) => {
            return refused(choices, ReadError::UnsupportedType).await
        }
        Err(FileError::TooLarge) => {
            return refused(choices, ReadError::TooLarge { declared: None }).await
        }
    };

    let filename = posted
        .filename
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "ticket".to_string());
    let outcome = relay(&state, cookie.as_deref(), fam.gid, filename, kind, bytes).await;
    drop(upload_permit);
    match outcome {
        Ok(analysis) if analysis.lines.is_empty() => refused(choices, ReadError::NoArticle).await,
        Ok(analysis) => Html(read_page(&fam, &analysis, &choices)).into_response(),
        Err(error) => refused(choices, error).await,
    }
}

/// The screen again, saying why the file was not read, the budget's
/// choices as they were posted.
async fn refused_page(
    state: &AppState,
    fam: &FamilyContext,
    cookie: Option<&str>,
    choices: BudgetChoices,
    error: ReadError,
) -> Response {
    let options = if fam.reaches_budget {
        Some(budget_options(state, fam.gid, cookie).await)
    } else {
        None
    };
    Html(form_page(fam, &choices, options.as_ref(), Some(error))).into_response()
}

/// Sends the file to apps/api as a fresh multipart request, its one `file`
/// field, and reads its answer.
async fn relay(
    state: &AppState,
    cookie: Option<&str>,
    gid: Uuid,
    filename: String,
    kind: ReceiptKind,
    bytes: Vec<u8>,
) -> Result<ReceiptAnalysis, ReadError> {
    let len = bytes.len() as u64;
    let part = reqwest::multipart::Part::stream_with_length(bytes, len)
        .file_name(filename)
        .mime_str(kind.mime())
        .map_err(|_| ReadError::Unavailable)?;
    let form = reqwest::multipart::Form::new().part("file", part);
    let mut req = state.http.post(format!(
        "{}/groups/{}/receipts",
        state.api_internal_base_url, gid
    ));
    if let Some(cookie) = cookie {
        req = req.header("cookie", cookie);
    }
    let resp = req
        .multipart(form)
        .send()
        .await
        .map_err(|_| ReadError::Unavailable)?;
    let status = resp.status();
    if status == reqwest::StatusCode::CREATED {
        return resp
            .json::<ReceiptAnalysis>()
            .await
            .map_err(|_| ReadError::Unavailable);
    }
    let body = resp.json::<serde_json::Value>().await.unwrap_or_default();
    let code = body.get("error").and_then(|v| v.as_str()).unwrap_or("");
    Err(api_error(status.as_u16(), code))
}

/// `Script::ReceiptImport`'s source.
pub(crate) const IMPORT_SCRIPT: &str = include_str!("../../receipt-import.js");

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1024 * 1024;

    #[test]
    fn the_four_accepted_types_are_known_by_their_first_bytes() {
        assert_eq!(sniff(b"%PDF-1.7\n..."), Some(ReceiptKind::Pdf));
        assert_eq!(
            sniff(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"),
            Some(ReceiptKind::Png)
        );
        assert_eq!(
            sniff(b"\xFF\xD8\xFF\xE0\0\x10JFIF"),
            Some(ReceiptKind::Jpeg)
        );
        assert_eq!(sniff(b"RIFF\x24\0\0\0WEBPVP8 "), Some(ReceiptKind::Webp));
    }

    #[test]
    fn anything_else_is_not_a_receipt_whatever_its_name() {
        assert_eq!(sniff(b""), None);
        assert_eq!(sniff(b"hello, this is text"), None);
        // GIF, HEIC, a RIFF that is a WAV, a cut PNG signature.
        assert_eq!(sniff(b"GIF89a\x01\0\x01\0"), None);
        assert_eq!(sniff(b"\0\0\0\x18ftypheic"), None);
        assert_eq!(sniff(b"RIFF\x24\0\0\0WAVEfmt "), None);
        // The `WEBP` mark without the `RIFF` container before it.
        assert_eq!(sniff(b"RIFX\x24\0\0\0WEBPVP8 "), None);
        assert_eq!(sniff(b"\0\0\0\0\x24\0\0\0WEBPVP8 "), None);
        assert_eq!(sniff(b"\x89PNG\r\n"), None);
        assert_eq!(sniff(b"%PD"), None);
    }

    #[test]
    fn an_empty_file_is_no_file() {
        assert_eq!(check_file(b""), Err(FileError::Missing));
    }

    #[test]
    fn a_file_of_another_type_is_refused() {
        assert_eq!(check_file(b"plain text"), Err(FileError::UnsupportedType));
    }

    #[test]
    fn a_file_up_to_the_attachments_cap_passes_one_byte_more_does_not() {
        let mut at_cap = b"%PDF-1.4\n".to_vec();
        at_cap.resize(MAX_ATTACHMENT_SIZE_BYTES as usize, b' ');
        assert_eq!(check_file(&at_cap), Ok(ReceiptKind::Pdf));
        at_cap.push(b' ');
        assert_eq!(check_file(&at_cap), Err(FileError::TooLarge));
    }

    #[test]
    fn the_cap_is_twenty_mo() {
        assert_eq!(MAX_ATTACHMENT_SIZE_BYTES, 20 * MIB);
    }

    #[test]
    fn a_size_is_written_in_whole_mo_rounded_up() {
        assert_eq!(size_in_mo(27 * MIB), 27);
        assert_eq!(size_in_mo(20 * MIB + 1), 21);
        assert_eq!(size_in_mo(1), 1);
    }

    #[test]
    fn a_file_too_large_says_its_size_when_known() {
        assert_eq!(
            error_message(ReadError::TooLarge {
                declared: Some(27 * MIB - 300)
            }),
            "Ce fichier fait 27 Mo : au-delà de 20 Mo, il est refusé. \
             Choisissez-en un plus léger, ou photographiez le ticket."
        );
        assert_eq!(
            error_message(ReadError::TooLarge { declared: None }),
            "Ce fichier dépasse 20 Mo : il est refusé. \
             Choisissez-en un plus léger, ou photographiez le ticket."
        );
    }

    #[test]
    fn a_declared_size_under_the_cap_is_not_quoted() {
        // The body declared, framing included, can be under the cap when
        // the browser does not say it: never « fait 3 Mo : au-delà de 20 ».
        assert_eq!(
            error_message(ReadError::TooLarge {
                declared: Some(3 * MIB)
            }),
            error_message(ReadError::TooLarge { declared: None })
        );
    }

    #[test]
    fn apps_api_refusals_are_mapped_to_their_state() {
        assert_eq!(
            api_error(400, "unsupported_file_type"),
            ReadError::UnsupportedType
        );
        assert_eq!(
            api_error(413, "file_too_large"),
            ReadError::TooLarge { declared: None }
        );
        for code in ["unreadable_file", "image_too_large", "ocr_timed_out"] {
            assert_eq!(api_error(422, code), ReadError::Unreadable, "{code}");
        }
        assert_eq!(api_error(422, "encrypted_pdf"), ReadError::Encrypted);
        assert_eq!(api_error(422, "too_many_pages"), ReadError::TooManyPages);
        assert_eq!(api_error(429, "too_many_attempts"), ReadError::TooMany);
        assert_eq!(api_error(503, "ocr_busy"), ReadError::Busy);
        assert_eq!(api_error(503, "uploads_busy"), ReadError::Busy);
        assert_eq!(api_error(503, "ocr_unavailable"), ReadError::Unavailable);
        assert_eq!(api_error(400, "missing_file"), ReadError::Missing);
        assert_eq!(api_error(500, ""), ReadError::Unavailable);
        assert_eq!(api_error(403, "forbidden"), ReadError::Unavailable);
    }

    #[test]
    fn every_state_has_its_own_french_message() {
        let all = [
            ReadError::Missing,
            ReadError::UnsupportedType,
            ReadError::TooLarge { declared: None },
            ReadError::Unreadable,
            ReadError::Encrypted,
            ReadError::TooManyPages,
            ReadError::NoArticle,
            ReadError::TooMany,
            ReadError::Busy,
            ReadError::Unavailable,
        ];
        let messages: Vec<String> = all.iter().map(|e| error_message(*e)).collect();
        for (i, m) in messages.iter().enumerate() {
            assert!(!m.is_empty());
            assert!(m.ends_with('.'), "{m}");
            assert!(!messages[i + 1..].contains(m), "{m} said twice");
        }
        assert_eq!(
            error_message(ReadError::UnsupportedType),
            "Ce type de fichier n'est pas pris en charge. \
             Choisissez un PDF, un PNG, un JPEG ou un WebP."
        );
    }

    #[test]
    fn the_hand_entry_is_offered_when_the_ticket_gave_nothing() {
        assert!(offers_manual_entry(ReadError::Unreadable));
        assert!(offers_manual_entry(ReadError::NoArticle));
        assert!(!offers_manual_entry(ReadError::UnsupportedType));
        assert!(!offers_manual_entry(ReadError::Busy));
    }

    #[test]
    fn the_budget_box_counts_only_for_a_member_who_reaches_the_budget() {
        let cat = Uuid::from_u128(3).to_string();
        let me = Uuid::from_u128(9).to_string();
        assert_eq!(
            budget_choices(true, Some("on"), Some(&cat), Some(&me)),
            BudgetChoices {
                to_budget: true,
                category: Some(Uuid::from_u128(3)),
                paid_by: Some(Uuid::from_u128(9)),
            }
        );
        // A forged box from a member without the access: dropped here,
        // apps/api would refuse the import anyway.
        assert_eq!(
            budget_choices(false, Some("on"), Some(&cat), Some(&me)),
            BudgetChoices::default()
        );
    }

    #[test]
    fn an_unticked_box_keeps_the_choices_for_the_next_screen() {
        let cat = Uuid::from_u128(3).to_string();
        assert_eq!(
            budget_choices(true, None, Some(&cat), Some("")),
            BudgetChoices {
                to_budget: false,
                category: Some(Uuid::from_u128(3)),
                paid_by: None,
            }
        );
    }

    #[test]
    fn sans_categorie_and_personne_are_none_and_garbage_too() {
        assert_eq!(
            budget_choices(true, Some("on"), Some(""), Some("not-a-uuid")),
            BudgetChoices {
                to_budget: true,
                category: None,
                paid_by: None,
            }
        );
    }

    // -- the screens ----------------------------------------------------------

    fn fam(reaches_budget: bool) -> FamilyContext {
        FamilyContext {
            gid: Uuid::nil(),
            name: "Foyer <Perrin>".to_string(),
            role: "standard".to_string(),
            edit_min_role: "admin".to_string(),
            reaches_budget,
            header: String::new(),
        }
    }

    fn options() -> BudgetOptions {
        BudgetOptions {
            categories: Some(Vec::new()),
            members: None,
        }
    }

    #[test]
    fn the_screen_is_a_multipart_form_with_a_file_and_a_photo() {
        let html = form_page(
            &fam(true),
            &BudgetChoices::default(),
            Some(&options()),
            None,
        );
        assert!(html.contains(r#"action="/stocks/receipt" enctype="multipart/form-data""#));
        assert!(html.contains(&format!(r#"name="file" accept="{ACCEPT}""#)));
        assert!(html.contains(r#"name="photo" accept="image/*" capture="environment""#));
        assert!(html.contains("Dans le stock de Foyer &lt;Perrin&gt;"));
        assert!(html.contains(&Script::ReceiptImport.tag()));
        // The reading's state is announced.
        assert!(html.contains(r#"role="status" aria-live="polite" data-busy-status"#));
        // The script's refusals carry the server's copy.
        assert!(html.contains(&format!(
            r#"data-message-type="{}""#,
            html_escape(&error_message(ReadError::UnsupportedType))
        )));
        assert!(html.contains("Ce fichier fait {size} Mo : au-delà de 20 Mo"));
    }

    #[test]
    fn the_budget_box_is_drawn_only_for_a_member_who_reaches_it() {
        let html = form_page(
            &fam(true),
            &BudgetChoices::default(),
            Some(&options()),
            None,
        );
        assert!(html.contains("Importer aussi dans le budget"));
        assert!(html.contains("<legend>Catégorie du budget par défaut</legend>"));
        assert!(html.contains("<legend>Payé par</legend>"));
        let html = form_page(&fam(false), &BudgetChoices::default(), None, None);
        assert!(!html.contains("to_budget"), "{html}");
        assert!(!html.contains("Catégorie du budget"), "{html}");
    }

    #[test]
    fn a_ticked_box_comes_back_ticked_after_a_refusal() {
        let choices = BudgetChoices {
            to_budget: true,
            ..BudgetChoices::default()
        };
        let html = form_page(
            &fam(true),
            &choices,
            Some(&options()),
            Some(ReadError::Unreadable),
        );
        assert!(html.contains(r#"name="to_budget" value="1" data-receipt-budget checked"#));
        assert!(html.contains(
            r#"<p class="notice error" role="alert" data-receipt-error>Le ticket n'a pas pu être lu"#
        ));
        assert!(html.contains(r#"<a href="/stocks/new">Ajouter les produits à la main</a>"#));
    }

    #[test]
    fn the_chosen_file_is_shown_in_the_scan_itself_its_button_full_width() {
        // Children of `.scan`, a flex column: « Retirer le fichier » takes
        // its whole width, as in the mock-up. Wrapped, it would shrink.
        let html = form_page(&fam(false), &BudgetChoices::default(), None, None);
        assert!(!html.contains("<div data-receipt-preview"), "{html}");
        assert!(html.contains(
            r#"<button type="button" class="secondary sm" data-receipt-clear data-receipt-preview hidden>Retirer le fichier</button>
</div>"#
        ));
        assert_eq!(html.matches("data-receipt-preview hidden").count(), 3);
    }

    #[test]
    fn without_a_refusal_the_alert_waits_hidden_for_the_script() {
        let html = form_page(&fam(false), &BudgetChoices::default(), None, None);
        assert!(
            html.contains(r#"<p class="notice error" role="alert" data-receipt-error hidden></p>"#)
        );
        assert!(!html.contains("Ajouter les produits à la main"));
    }

    fn analysis(store: Option<&str>, lines: usize) -> ReceiptAnalysis {
        use manage_our_home_shared::dto::receipts::{ReceiptConfidence, ReceiptLine};
        use manage_our_home_shared::validation::stocks::ReceptionMode;
        ReceiptAnalysis {
            receipt_id: Uuid::nil(),
            store: store.map(str::to_string),
            purchased_on: chrono::NaiveDate::from_ymd_opt(2026, 11, 28),
            total_cents: None,
            total_mismatch: None,
            unreadable_lines: 0,
            lines: (0..lines)
                .map(|_| ReceiptLine {
                    label: "CAFE <MOULU> 250G".to_string(),
                    name: "Cafe <moulu>".to_string(),
                    category: None,
                    category_label: None,
                    confidence: ReceiptConfidence::None,
                    quantity: 250.0,
                    unit: "g".to_string(),
                    price_cents: 349,
                    mode: ReceptionMode::New,
                    stock_item: None,
                })
                .collect(),
        }
    }

    #[test]
    fn the_lines_read_are_listed_escaped_and_nothing_is_said_written() {
        let html = read_page(
            &fam(true),
            &analysis(Some("SUPER <U>"), 2),
            &BudgetChoices::default(),
        );
        assert!(html.contains("Ticket du 28/11/2026 · SUPER &lt;U&gt;"));
        assert!(html.contains("2 lignes lues."));
        assert!(html.contains("<strong>Cafe &lt;moulu&gt;</strong>"));
        assert!(html.contains("250 g"));
        assert!(html.contains("3,49 €"));
        assert!(html.contains("rien n'a été ajouté au stock."));
        let html = read_page(
            &fam(true),
            &analysis(None, 1),
            &BudgetChoices {
                to_budget: true,
                ..BudgetChoices::default()
            },
        );
        assert!(html.contains(r#"<p class="eyebrow">Ticket du 28/11/2026</p>"#));
        assert!(html.contains("1 ligne lue."));
        assert!(html.contains("rien n'a été ajouté au stock ni au budget."));
    }

    // -- the route, a file over the cap without JavaScript ------------------

    mod route {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        use std::time::Duration;

        use axum::body::{Body, Bytes};
        use axum::http::{header, HeaderMap, Method, Request, Response, StatusCode};
        use axum::response::IntoResponse;
        use axum::routing::{get, post};
        use axum::{Json, Router};
        use http_body_util::channel::Channel;
        use manage_our_home_http_guard::{BodyReadLimits, UploadGate, MAX_UPLOAD_BODY_BYTES};
        use tower::ServiceExt;
        use uuid::Uuid;

        use super::MIB;
        use crate::state::AppState;

        const BOUNDARY: &str = "----receiptboundary";

        async fn me(headers: HeaderMap) -> Response<Body> {
            let user = headers
                .get(header::COOKIE)
                .and_then(|v| v.to_str().ok())
                .and_then(|c| c.strip_prefix("session="))
                .and_then(|id| id.parse::<Uuid>().ok());
            match user {
                Some(id) => Json(serde_json::json!({
                    "user_id": id,
                    "email": "membre@example.test",
                    "display_name": "Membre",
                    "email_verified": true,
                }))
                .into_response(),
                None => StatusCode::UNAUTHORIZED.into_response(),
            }
        }

        /// apps/api: the member owns one family; a receipt that reaches
        /// it is counted, and refused.
        async fn web() -> (Router, Arc<AtomicUsize>) {
            let relayed = Arc::new(AtomicUsize::new(0));
            let counted = relayed.clone();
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
                            "members": [
                                {
                                    "user_id": Uuid::from_u128(0x7),
                                    "role": "admin",
                                    "display_name": "Autre",
                                    "email": "autre@example.test",
                                },
                                {
                                    "user_id": Uuid::from_u128(0x1043),
                                    "role": "owner",
                                    "display_name": "Membre",
                                    "email": "membre@example.test",
                                },
                            ],
                        }))
                    }),
                )
                .route(
                    "/groups/{gid}/receipts",
                    post(move || async move {
                        counted.fetch_add(1, Ordering::SeqCst);
                        StatusCode::INTERNAL_SERVER_ERROR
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
            (router, relayed)
        }

        /// The form as a browser sends it: the file, the empty photo, then
        /// the budget's box ticked.
        fn form_with_file_of(size: usize) -> Vec<u8> {
            let mut body = format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"ticket.pdf\"\r\nContent-Type: application/pdf\r\n\r\n"
            )
            .into_bytes();
            let mut file = b"%PDF-1.4\n".to_vec();
            file.resize(size, b' ');
            body.extend_from_slice(&file);
            body.extend_from_slice(
                format!(
                    "\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"photo\"; filename=\"\"\r\nContent-Type: application/octet-stream\r\n\r\n\
                     \r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"to_budget\"\r\n\r\n1\
                     \r\n--{BOUNDARY}--\r\n"
                )
                .as_bytes(),
            );
            body
        }

        fn request(body: Body, length: Option<usize>) -> Request<Body> {
            let session = Uuid::from_u128(0x1043);
            let mut req = Request::builder()
                .method(Method::POST)
                .uri("/stocks/receipt")
                .header(header::COOKIE, format!("session={session}"))
                .header(
                    header::CONTENT_TYPE,
                    format!("multipart/form-data; boundary={BOUNDARY}"),
                );
            if let Some(length) = length {
                req = req.header(header::CONTENT_LENGTH, length);
            }
            req.body(body).unwrap()
        }

        async fn page(router: Router, req: Request<Body>) -> (StatusCode, String) {
            let resp = tokio::time::timeout(Duration::from_secs(20), router.oneshot(req))
                .await
                .expect("no answer within 20 s")
                .unwrap();
            let status = resp.status();
            let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
                .await
                .unwrap();
            (status, String::from_utf8(bytes.to_vec()).unwrap())
        }

        /// Just over the cap, under the route's body limit: the whole form
        /// is read, the box comes back ticked.
        #[tokio::test]
        async fn a_file_just_over_the_cap_is_too_large_and_the_box_kept() {
            let (router, relayed) = web().await;
            let body = form_with_file_of(20 * MIB as usize + 1);
            let len = body.len();
            assert!(len < MAX_UPLOAD_BODY_BYTES);
            let (status, html) = page(router, request(Body::from(body), Some(len))).await;
            assert_eq!(status, StatusCode::OK);
            assert!(
                html.contains("Ce fichier fait 21 Mo : au-delà de 20 Mo"),
                "{html}"
            );
            assert!(html.contains(r#"data-receipt-budget checked"#), "{html}");
            assert_eq!(relayed.load(Ordering::SeqCst), 0);
        }

        /// The read stopped before the budget's fields: the payer is the
        /// member, as on the empty screen, not « Personne ».
        fn payer_is_the_member(html: &str) {
            let me = Uuid::from_u128(0x1043);
            assert!(
                html.contains(&format!(r#"name="paid_by" value="{me}" checked"#)),
                "{html}"
            );
            assert!(
                !html.contains(r#"name="paid_by" value="" checked"#),
                "{html}"
            );
        }

        /// Past the route's body limit, its length declared: refused for
        /// its size, which is quoted, not « Service indisponible ».
        #[tokio::test]
        async fn a_declared_body_past_the_limit_is_too_large_with_its_size() {
            let (router, relayed) = web().await;
            let body = form_with_file_of(27 * MIB as usize - 4096);
            let len = body.len();
            assert!(len > MAX_UPLOAD_BODY_BYTES);
            let (status, html) = page(router, request(Body::from(body), Some(len))).await;
            assert_eq!(status, StatusCode::OK);
            assert!(
                html.contains("Ce fichier fait 27 Mo : au-delà de 20 Mo"),
                "{html}"
            );
            assert!(!html.contains("indisponible"), "{html}");
            payer_is_the_member(&html);
            assert_eq!(relayed.load(Ordering::SeqCst), 0);
        }

        /// Past the limit, its length not declared (chunked): refused for
        /// its size, without one to quote.
        #[tokio::test]
        async fn an_undeclared_body_past_the_limit_is_too_large() {
            let (router, relayed) = web().await;
            let body = form_with_file_of(27 * MIB as usize);
            let (mut tx, rx) = Channel::<Bytes>::new(4);
            tokio::spawn(async move {
                for chunk in body.chunks(64 * 1024) {
                    if tx.send_data(Bytes::copy_from_slice(chunk)).await.is_err() {
                        return;
                    }
                }
            });
            let (status, html) = page(router, request(Body::new(rx), None)).await;
            assert_eq!(status, StatusCode::OK);
            assert!(
                html.contains("Ce fichier dépasse 20 Mo : il est refusé"),
                "{html}"
            );
            assert!(!html.contains("indisponible"), "{html}");
            payer_is_the_member(&html);
            assert_eq!(relayed.load(Ordering::SeqCst), 0);
        }
    }
}
