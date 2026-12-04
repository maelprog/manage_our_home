//! The till receipt an expense was imported from, as its proof (#1045):
//! the « Justificatif » card of the expense's edit screen — the ticket's day
//! and store, its picture or its PDF, « Ouvrir le ticket », the other
//! expenses of the same ticket — and its file, relayed from apps/api and
//! served from this origin (`/budget/:id/receipt`), as an event's
//! attachments are (`routes::agenda::attachments`). A file that cannot be
//! shown — its object gone, or the storage not answering — gets the page
//! « Fichier indisponible » instead (#1069), found on the click only: the
//! edit screen never asks the storage.
//!
//! Under the budget's bar (`family_context`), as apps/api's routes: a member
//! under the family's threshold gets the 404 of an unknown path.

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use chrono::NaiveDate;
use manage_our_home_shared::dto::budget::EntryReceiptResponse;
use manage_our_home_shared::validation::budget::format_euros;
use uuid::Uuid;

use crate::app::{html_escape, shell_with_header, Width};
use crate::icons::{icon, Icon};
use crate::layout::CurrentUser;
use crate::routes::agenda::attachments::RELAYED_HEADERS;
use crate::state::{api_request_auth, AppState};

use super::edit::fetch_entry;
use super::{
    budget_cookie, entry_not_found_page, family_context, service_unavailable_page, FamilyContext,
};

/// The path the receipt of `entry_id` is served at, from this origin.
fn file_path(entry_id: Uuid) -> String {
    format!("/budget/{entry_id}/receipt")
}

/// What the disclosure of the ticket's other expenses says: how many there
/// are.
pub(crate) fn others_summary(n: usize) -> String {
    if n == 1 {
        "L'autre dépense de ce ticket".to_string()
    } else {
        format!("Les {n} autres dépenses de ce ticket")
    }
}

/// The sentence over « Supprimer » on the ticket's last expense: deleting it
/// deletes the ticket's file too (`apps/api` `delete_budget_entry`). `None`
/// while the ticket has other expenses.
pub(crate) fn last_expense_note(entry_id: Uuid, receipt: &EntryReceiptResponse) -> Option<String> {
    receipt.entries.iter().all(|e| e.id == entry_id).then(|| {
        r#"<p class="muted">C'est la dernière dépense liée à ce ticket : en la supprimant, vous supprimez aussi le fichier du ticket.</p>"#
            .to_string()
    })
}

/// The « Justificatif » card of the expense `entry_id`, imported from
/// `receipt`. `spent_at` is the expense's day, the ticket's when none was
/// read on it (the import dated its expenses so).
pub(crate) fn receipt_card(
    entry_id: Uuid,
    spent_at: NaiveDate,
    receipt: &EntryReceiptResponse,
) -> String {
    let file = file_path(entry_id);
    let day = receipt.purchased_on.unwrap_or(spent_at);
    let store = receipt
        .store_name
        .as_deref()
        .map(|s| format!(" · {}", html_escape(s)))
        .unwrap_or_default();
    // A picture is shown; a PDF is a tile of its kind and its name. A
    // picture that fails to load folds its gallery away for the line under
    // it (`data-receipt-preview`, `enhance.js`, #1069): the screen does not
    // ask the storage whether the file is there, the click on « Ouvrir le
    // ticket » says it.
    let pdf = receipt.mime_type == "application/pdf";
    let tile = if pdf {
        format!(
            r#"<a class="thumb" href="{file}" target="_blank" rel="noopener" aria-label="Ouvrir le ticket (PDF)">{doc}<span class="kind">PDF</span><span>{name}</span></a>"#,
            doc = icon(Icon::Document),
            name = html_escape(&receipt.filename),
        )
    } else {
        format!(
            r#"<a class="thumb" href="{file}" target="_blank" rel="noopener" aria-label="Ouvrir le ticket (image)"><img src="{file}" alt="" loading="lazy"></a>"#
        )
    };
    let others: String = receipt
        .entries
        .iter()
        .filter(|e| e.id != entry_id)
        .map(|e| {
            format!(
                r#"<li class="list-row"><a href="/budget/{id}">{name}</a><span>{amount}</span></li>"#,
                id = e.id,
                name = html_escape(&e.name),
                amount = html_escape(&format_euros(e.amount)),
            )
        })
        .collect();
    let gallery = if pdf {
        format!(r#"<ul class="gallery"><li>{tile}</li></ul>"#)
    } else {
        format!(
            r#"<ul class="gallery" data-receipt-preview><li>{tile}</li></ul>
<p class="muted" data-receipt-fold hidden>Aperçu indisponible pour le moment.</p>"#
        )
    };
    let n = receipt.entries.iter().filter(|e| e.id != entry_id).count();
    let others = if n == 0 {
        String::new()
    } else {
        format!(
            r#"<details><summary>{summary}</summary><ul class="list">{others}</ul></details>"#,
            summary = html_escape(&others_summary(n)),
        )
    };
    format!(
        r#"<section class="card" aria-labelledby="receipt-title">
<h2 id="receipt-title">Justificatif</h2>
<p>Ticket du <time datetime="{iso}">{fr}</time>{store}</p>
{gallery}
<p class="actions"><a class="btn secondary" href="{file}" target="_blank" rel="noopener">{doc}Ouvrir le ticket</a></p>
{others}
</section>"#,
        iso = day.format("%Y-%m-%d"),
        fr = day.format("%d/%m/%Y"),
        doc = icon(Icon::Document),
    )
}

/// What the edit screen of an expense shows of its ticket: the card, and the
/// note over « Supprimer » on the ticket's last expense; both empty for an
/// expense without one.
#[derive(Default)]
pub(crate) struct Proof {
    pub card: String,
    pub last_note: String,
}

impl Proof {
    pub(crate) fn of(
        entry_id: Uuid,
        spent_at: NaiveDate,
        receipt: Option<&EntryReceiptResponse>,
    ) -> Self {
        let Some(receipt) = receipt else {
            return Proof::default();
        };
        Proof {
            card: receipt_card(entry_id, spent_at, receipt),
            last_note: last_expense_note(entry_id, receipt).unwrap_or_default(),
        }
    }
}

/// The receipt of an expense, or `None` when apps/api gives none — no such
/// receipt any more, or no answer: the edit screen then shows the form
/// alone.
pub(crate) async fn fetch_receipt(
    state: &AppState,
    gid: Uuid,
    entry_id: Uuid,
    cookie: Option<&str>,
) -> Option<EntryReceiptResponse> {
    let resp = api_request_auth(
        state,
        reqwest::Method::GET,
        &format!("/groups/{gid}/budget-entries/{entry_id}/receipt"),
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

/// `GET /budget/:id/receipt` — the receipt's file, shown in the page, of
/// the type apps/api stored it under; `nosniff` set here whatever apps/api
/// said. No member of the family past the budget's bar and no expense with
/// a receipt get one answer, the expense's 404; a file that cannot be
/// shown, the page « Fichier indisponible » (`unavailable`).
pub async fn file(
    CurrentUser(me): CurrentUser,
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(entry_id): Path<Uuid>,
) -> Response {
    let fam = match family_context(&state, &headers, &me, &format!("/budget/{entry_id}")).await {
        Ok(fam) => fam,
        Err(answer) => return *answer,
    };
    let mut req = state.http.get(format!(
        "{}/groups/{}/budget-entries/{entry_id}/receipt/content",
        state.api_internal_base_url, fam.gid
    ));
    if let Some(cookie) = budget_cookie(&headers) {
        req = req.header(header::COOKIE, cookie);
    }
    let resp = req.send().await;
    let resp = match (
        file_answer(resp.as_ref().ok().map(|r| r.status().as_u16())),
        resp,
    ) {
        (FileAnswer::Served, Ok(resp)) => resp,
        (FileAnswer::Unknown, _) => {
            return (StatusCode::NOT_FOUND, entry_not_found_page()).into_response()
        }
        (answer, _) => {
            let cookie = budget_cookie(&headers);
            return unavailable(
                &state,
                &fam,
                entry_id,
                cookie.as_deref(),
                answer == FileAnswer::Missing,
            )
            .await;
        }
    };
    let mut out = Response::builder().status(StatusCode::OK);
    for name in RELAYED_HEADERS {
        if let Some(value) = resp.headers().get(&name) {
            out = out.header(name, value.clone());
        }
    }
    out.header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Body::new(reqwest::Body::from(resp)))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

/// What apps/api's answer to the receipt's content says of the file
/// (#1069): served; no such expense, ticket or access (`403`/`404`, the
/// expense's 404 here); a ticket whose object is gone from the storage
/// (`410`); or a storage, or an apps/api, that did not answer (anything
/// else, `None` for no answer at all).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FileAnswer {
    Served,
    Unknown,
    Missing,
    Down,
}

pub(crate) fn file_answer(status: Option<u16>) -> FileAnswer {
    match status {
        Some(200) => FileAnswer::Served,
        Some(403 | 404) => FileAnswer::Unknown,
        Some(410) => FileAnswer::Missing,
        _ => FileAnswer::Down,
    }
}

/// The page « Fichier indisponible » (#1069), in place of the file of the
/// expense `entry_id`'s ticket: why it cannot be shown — `missing`, the
/// object is gone; otherwise the storage did not answer, and « Réessayer »
/// asks again —, then what the ticket still holds: its day (`None` when
/// neither the ticket nor the expense gives one), its store, its expenses
/// and their total, summed in cents (the total read on the ticket is not
/// kept).
pub(crate) fn unavailable_body(
    entry_id: Uuid,
    day: Option<NaiveDate>,
    receipt: &EntryReceiptResponse,
    missing: bool,
) -> String {
    let file = file_path(entry_id);
    let name = receipt
        .entries
        .iter()
        .find(|e| e.id == entry_id)
        .map(|e| format!(" · {}", html_escape(&e.name)))
        .unwrap_or_default();
    let why = if missing {
        "Ce fichier n'existe plus sur le serveur : il ne peut pas être rouvert."
    } else {
        "Le stockage des fichiers ne répond pas pour le moment. Réessayez dans quelques instants."
    };
    let store = receipt
        .store_name
        .as_deref()
        .map(|s| format!(" · {}", html_escape(s)))
        .unwrap_or_default();
    let ticket = match day {
        Some(day) => format!(
            r#"Ticket du <time datetime="{iso}">{fr}</time>{store}"#,
            iso = day.format("%Y-%m-%d"),
            fr = day.format("%d/%m/%Y"),
        ),
        None => format!("Ticket de caisse{store}"),
    };
    let n = receipt.entries.len();
    let cents: i64 = receipt
        .entries
        .iter()
        .map(|e| (e.amount * 100.0).round() as i64)
        .sum();
    let retry = if missing {
        String::new()
    } else {
        format!(r#"<a class="btn secondary" href="{file}">Réessayer</a>"#)
    };
    format!(
        r#"<section class="card sheet" aria-labelledby="unavailable-title">
<div class="page-header"><hgroup><p class="eyebrow">Justificatif{name}</p><h1 id="unavailable-title">Fichier indisponible</h1></hgroup></div>
<p class="notice error" role="alert">{why} Les dépenses de ce ticket restent inchangées.</p>
<p>{ticket}</p>
<p>{n} {expenses} · <strong>{total}</strong> au total</p>
<p class="actions"><a class="btn" href="/budget/{entry_id}">Retour à la dépense</a>{retry}</p>
<p><a href="/budget">Retour au budget</a></p>
</section>"#,
        expenses = if n == 1 { "dépense" } else { "dépenses" },
        total = html_escape(&format_euros(cents as f64 / 100.0)),
    )
}

/// The answer to a file that cannot be shown (#1069): the page « Fichier
/// indisponible », `404` when the object is gone, `503` when the storage
/// did not answer — the status a browser and a cache read, the page the
/// member who clicked reads. Its ticket comes from apps/api's database, not
/// the storage; the expense's day only when the ticket has none. Without
/// the ticket either, the expense's 404 or the service's 503.
async fn unavailable(
    state: &AppState,
    fam: &FamilyContext,
    entry_id: Uuid,
    cookie: Option<&str>,
    missing: bool,
) -> Response {
    let Some(receipt) = fetch_receipt(state, fam.gid, entry_id, cookie).await else {
        return if missing {
            (StatusCode::NOT_FOUND, entry_not_found_page()).into_response()
        } else {
            manage_our_home_http_guard::service_unavailable(
                service_unavailable_page().into_response(),
            )
        };
    };
    let day = match receipt.purchased_on {
        Some(day) => Some(day),
        None => fetch_entry(state, fam.gid, entry_id, cookie)
            .await
            .ok()
            .map(|e| e.spent_at),
    };
    let page = Html(shell_with_header(
        Width::Form,
        "Fichier indisponible",
        &fam.header,
        &unavailable_body(entry_id, day, &receipt, missing),
    ));
    if missing {
        (StatusCode::NOT_FOUND, page).into_response()
    } else {
        manage_our_home_http_guard::service_unavailable(page.into_response())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use manage_our_home_shared::dto::budget::ReceiptExpense;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 2).unwrap()
    }

    fn expense(n: u128, name: &str, amount: f64) -> ReceiptExpense {
        ReceiptExpense {
            id: id(n),
            name: name.to_string(),
            amount,
        }
    }

    fn receipt(mime_type: &str, entries: Vec<ReceiptExpense>) -> EntryReceiptResponse {
        EntryReceiptResponse {
            id: id(99),
            store_name: Some("Le Panier Frais".to_string()),
            purchased_on: Some(day()),
            mime_type: mime_type.to_string(),
            filename: "ticket-02-12-2026.jpg".to_string(),
            content_url: "/groups/x/budget-entries/y/receipt/content".to_string(),
            entries,
        }
    }

    #[test]
    fn the_other_expenses_are_counted_in_words() {
        assert_eq!(others_summary(1), "L'autre dépense de ce ticket");
        assert_eq!(others_summary(12), "Les 12 autres dépenses de ce ticket");
    }

    #[test]
    fn the_card_says_the_tickets_day_and_store() {
        let html = receipt_card(
            id(1),
            day(),
            &receipt("image/jpeg", vec![expense(1, "Lait", 7.14)]),
        );
        assert!(
            html.contains("<h2 id=\"receipt-title\">Justificatif</h2>"),
            "{html}"
        );
        assert!(
            html.contains(
                r#"<p>Ticket du <time datetime="2026-12-02">02/12/2026</time> · Le Panier Frais</p>"#
            ),
            "{html}"
        );
    }

    #[test]
    fn without_a_day_read_the_ticket_takes_the_expenses_and_without_a_store_none() {
        let mut r = receipt("image/png", vec![expense(1, "Lait", 7.14)]);
        r.purchased_on = None;
        r.store_name = None;
        let spent = NaiveDate::from_ymd_opt(2026, 11, 28).unwrap();
        let html = receipt_card(id(1), spent, &r);
        assert!(
            html.contains(r#"<p>Ticket du <time datetime="2026-11-28">28/11/2026</time></p>"#),
            "{html}"
        );
    }

    #[test]
    fn a_picture_is_shown_and_opens_the_file_from_this_origin() {
        let html = receipt_card(
            id(1),
            day(),
            &receipt("image/jpeg", vec![expense(1, "Lait", 7.14)]),
        );
        let file = format!("/budget/{}/receipt", id(1));
        assert!(
            html.contains(&format!(
                r#"<a class="thumb" href="{file}" target="_blank" rel="noopener" aria-label="Ouvrir le ticket (image)"><img src="{file}" alt="" loading="lazy"></a>"#
            )),
            "{html}"
        );
        assert!(
            html.contains(&format!(
                r#"<a class="btn secondary" href="{file}" target="_blank" rel="noopener">"#
            )),
            "{html}"
        );
        assert!(html.contains("Ouvrir le ticket</a>"), "{html}");
    }

    #[test]
    fn a_pdf_is_a_tile_with_its_kind_and_its_name() {
        let mut r = receipt("application/pdf", vec![expense(1, "Lait", 7.14)]);
        r.filename = "ticket-02-12-2026.pdf".to_string();
        let html = receipt_card(id(1), day(), &r);
        assert!(
            html.contains(r#"aria-label="Ouvrir le ticket (PDF)""#),
            "{html}"
        );
        assert!(
            html.contains(r#"<span class="kind">PDF</span><span>ticket-02-12-2026.pdf</span>"#),
            "{html}"
        );
        assert!(!html.contains("<img"), "{html}");
    }

    #[test]
    fn the_other_expenses_of_the_ticket_link_to_their_own_screens() {
        let r = receipt(
            "image/jpeg",
            vec![
                expense(2, "Beurre <doux>", 2.35),
                expense(1, "Lait", 7.14),
                expense(3, "Yaourts", 2.96),
            ],
        );
        let html = receipt_card(id(1), day(), &r);
        assert!(
            html.contains("<summary>Les 2 autres dépenses de ce ticket</summary>"),
            "{html}"
        );
        assert!(
            html.contains(&format!(
                r#"<li class="list-row"><a href="/budget/{}">Beurre &lt;doux&gt;</a><span>2,35 €</span></li>"#,
                id(2)
            )),
            "{html}"
        );
        assert!(
            html.contains(&format!(r#"href="/budget/{}""#, id(3))),
            "{html}"
        );
        // Not the expense shown.
        assert!(
            !html.contains(&format!(r#"href="/budget/{}""#, id(1))),
            "{html}"
        );
    }

    #[test]
    fn the_last_expense_has_no_list_and_says_its_delete_takes_the_file() {
        let r = receipt("image/jpeg", vec![expense(1, "Lait", 7.14)]);
        let html = receipt_card(id(1), day(), &r);
        assert!(!html.contains("<details"), "{html}");
        assert_eq!(
            last_expense_note(id(1), &r).as_deref(),
            Some(
                r#"<p class="muted">C'est la dernière dépense liée à ce ticket : en la supprimant, vous supprimez aussi le fichier du ticket.</p>"#
            )
        );
        let two = receipt(
            "image/jpeg",
            vec![expense(1, "Lait", 7.14), expense(2, "Pain", 1.0)],
        );
        assert_eq!(last_expense_note(id(1), &two), None);
    }

    #[test]
    fn the_store_read_on_the_ticket_is_escaped() {
        let mut r = receipt("image/jpeg", vec![expense(1, "Lait", 7.14)]);
        r.store_name = Some("<b>Chez Paul</b>".to_string());
        let html = receipt_card(id(1), day(), &r);
        assert!(
            html.contains("· &lt;b&gt;Chez Paul&lt;/b&gt;</p>"),
            "{html}"
        );
    }

    #[test]
    fn a_picture_can_fold_into_a_line_saying_the_preview_is_missing() {
        let html = receipt_card(
            id(1),
            day(),
            &receipt("image/jpeg", vec![expense(1, "Lait", 7.14)]),
        );
        assert!(
            html.contains(r#"<ul class="gallery" data-receipt-preview><li><a class="thumb""#),
            "{html}"
        );
        assert!(
            html.contains(
                r#"<p class="muted" data-receipt-fold hidden>Aperçu indisponible pour le moment.</p>"#
            ),
            "{html}"
        );
    }

    #[test]
    fn a_pdf_has_no_picture_to_fold() {
        let html = receipt_card(
            id(1),
            day(),
            &receipt("application/pdf", vec![expense(1, "Lait", 7.14)]),
        );
        assert!(html.contains(r#"<ul class="gallery"><li>"#), "{html}");
        assert!(!html.contains("data-receipt-preview"), "{html}");
        assert!(!html.contains("data-receipt-fold"), "{html}");
    }

    #[test]
    fn apps_api_answer_says_what_became_of_the_file() {
        assert_eq!(file_answer(Some(200)), FileAnswer::Served);
        assert_eq!(file_answer(Some(404)), FileAnswer::Unknown);
        assert_eq!(file_answer(Some(403)), FileAnswer::Unknown);
        assert_eq!(file_answer(Some(410)), FileAnswer::Missing);
        assert_eq!(file_answer(Some(500)), FileAnswer::Down);
        assert_eq!(file_answer(Some(503)), FileAnswer::Down);
        assert_eq!(file_answer(None), FileAnswer::Down);
    }

    fn proof_ticket() -> EntryReceiptResponse {
        receipt(
            "image/jpeg",
            vec![
                expense(2, "Beurre", 2.35),
                expense(1, "Lait <demi>", 7.14),
                expense(3, "Yaourts", 0.1),
            ],
        )
    }

    #[test]
    fn a_missing_file_says_so_with_what_the_ticket_holds() {
        let html = unavailable_body(id(1), Some(day()), &proof_ticket(), true);
        assert!(
            html.contains(r#"<p class="eyebrow">Justificatif · Lait &lt;demi&gt;</p><h1 id="unavailable-title">Fichier indisponible</h1>"#),
            "{html}"
        );
        assert!(
            html.contains(r#"<p class="notice error" role="alert">Ce fichier n'existe plus sur le serveur : il ne peut pas être rouvert. Les dépenses de ce ticket restent inchangées.</p>"#),
            "{html}"
        );
        assert!(
            html.contains(
                r#"<p>Ticket du <time datetime="2026-12-02">02/12/2026</time> · Le Panier Frais</p>"#
            ),
            "{html}"
        );
        // 2,35 + 7,14 + 0,10, summed in cents.
        assert!(
            html.contains("<p>3 dépenses · <strong>9,59 €</strong> au total</p>"),
            "{html}"
        );
        assert!(
            html.contains(&format!(
                r#"<a class="btn" href="/budget/{}">Retour à la dépense</a>"#,
                id(1)
            )),
            "{html}"
        );
        assert!(
            html.contains(r#"<a href="/budget">Retour au budget</a>"#),
            "{html}"
        );
        assert!(!html.contains("Réessayer"), "{html}");
    }

    #[test]
    fn a_storage_not_answering_offers_to_try_again() {
        let html = unavailable_body(id(1), Some(day()), &proof_ticket(), false);
        assert!(
            html.contains(r#"<p class="notice error" role="alert">Le stockage des fichiers ne répond pas pour le moment. Réessayez dans quelques instants. Les dépenses de ce ticket restent inchangées.</p>"#),
            "{html}"
        );
        assert!(
            html.contains(&format!(
                r#"<a class="btn secondary" href="/budget/{}/receipt">Réessayer</a>"#,
                id(1)
            )),
            "{html}"
        );
    }

    #[test]
    fn the_total_rounds_each_amount_to_its_cent() {
        // 0,29 € and 1,15 € are 28,999… and 114,999… cents as f64: cut
        // rather than rounded, they would sum to 1,42 €.
        let r = receipt(
            "image/png",
            vec![expense(1, "Lait", 0.29), expense(2, "Pain", 1.15)],
        );
        let html = unavailable_body(id(1), Some(day()), &r, true);
        assert!(
            html.contains("<p>2 dépenses · <strong>1,44 €</strong> au total</p>"),
            "{html}"
        );
    }

    #[test]
    fn one_expense_is_counted_alone_and_no_day_says_none() {
        let mut r = receipt("image/png", vec![expense(1, "Lait", 7.14)]);
        r.store_name = None;
        let html = unavailable_body(id(1), None, &r, true);
        assert!(
            html.contains("<p>1 dépense · <strong>7,14 €</strong> au total</p>"),
            "{html}"
        );
        assert!(html.contains("<p>Ticket de caisse</p>"), "{html}");
        assert!(!html.contains("<time"), "{html}");
    }
}
