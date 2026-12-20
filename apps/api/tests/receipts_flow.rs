//! `POST /groups/{id}/receipts` (#1040): a till receipt uploaded, read and
//! proposed as stock lines; `POST /groups/{id}/receipts/{receipt_id}/import`
//! (#1041): its lines, corrected, written to the stock and the budget.
//!
//! The readings need the readers of the API's image (Tesseract, poppler)
//! and a real MinIO for the object; a test that needs either and finds it
//! missing prints `skipping <its name>`, which fails ci.yml's `test` job.
//! Every upload runs alone in the process (`serial`): while a reading goes,
//! any other upload is answered 503, which is what one test checks.

mod common;

use std::sync::{Arc, Mutex};

use axum::http::{header, Method, StatusCode};
use chrono::{Duration, Utc};
use common::{
    assert_status, call, call_upload, json_body, real_minio_from_env, set_cookie, test_router,
    test_router_with_storage,
};
use manage_our_home::jobs::retention_purge::{
    purge_receipts, ReceiptPurgeCounts, RetentionCutoffs,
};
use manage_our_home::receipts::ocr::{self, MAX_FILE_BYTES};
use manage_our_home_shared::dto::receipts::{ReceiptAnalysis, ReceiptLine};
use serde_json::json;
use serial_test::serial;
use sqlx::PgPool;
use uuid::Uuid;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/receipts");

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{FIXTURES}/{name}")).unwrap()
}

/// Whether the readers are installed; prints the skip line when not.
fn readers_present(test: &str) -> bool {
    let missing: Vec<_> = [
        "/usr/bin/tesseract",
        "/usr/bin/pdfinfo",
        "/usr/bin/pdftotext",
        "/usr/bin/pdftoppm",
    ]
    .into_iter()
    .filter(|path| !std::path::Path::new(path).exists())
    .collect();
    if missing.is_empty() {
        return true;
    }
    eprintln!("skipping {test}: missing {}", missing.join(", "));
    false
}

/// A router on the real MinIO, or `None` after the skip line.
fn router_with_minio(db: &PgPool, test: &str) -> Option<axum::Router> {
    if !readers_present(test) {
        return None;
    }
    let Some((s3, bucket)) = real_minio_from_env() else {
        eprintln!(
            "skipping {test}: no MINIO_ENDPOINT/ACCESS_KEY/SECRET_KEY/BUCKET in the environment"
        );
        return None;
    };
    Some(test_router_with_storage(
        db.clone(),
        manage_our_home::storage::Storage::new(s3, bucket),
    ))
}

async fn register_verify_login(router: &axum::Router, db: &PgPool, email: &str) -> String {
    let password = "receipt-password1";
    call(
        router,
        Method::POST,
        "/auth/register",
        None,
        Some(json!({"email": email, "password": password, "display_name": email, "declares_minimum_age": true, "accepts_terms": true})),
    )
    .await;
    let token = common::verification_token(db, email).await;
    call(
        router,
        Method::GET,
        &format!("/auth/verify-email?token={token}"),
        None,
        None,
    )
    .await;
    let login = call(
        router,
        Method::POST,
        "/auth/login",
        None,
        Some(json!({"email": email, "password": password})),
    )
    .await;
    set_cookie(&login).unwrap()
}

/// A family of one: its owner's cookie and the group's id.
async fn family(router: &axum::Router, db: &PgPool, name: &str) -> (String, String) {
    let cookie = register_verify_login(router, db, &format!("{name}@example.test")).await;
    let res = call(
        router,
        Method::POST,
        "/groups",
        Some(&cookie),
        Some(json!({"name": name})),
    )
    .await;
    assert_status(&res, StatusCode::CREATED);
    let group = json_body(res).await["id"].as_str().unwrap().to_string();
    (cookie, group)
}

fn uri(group: &str) -> String {
    format!("/groups/{group}/receipts")
}

async fn upload(
    router: &axum::Router,
    cookie: &str,
    group: &str,
    name: &str,
    bytes: &[u8],
) -> axum::http::Response<axum::body::Body> {
    call_upload(router, &uri(group), cookie, name, bytes).await
}

async fn receipts_rows(db: &PgPool) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM receipts")
        .fetch_one(db)
        .await
        .unwrap()
}

async fn stock_and_budget_rows(db: &PgPool) -> (i64, i64) {
    sqlx::query_as(
        "SELECT (SELECT count(*) FROM stock_items), (SELECT count(*) FROM budget_entries)",
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// What every reading of the fixture proposes, in ticket order: label,
/// name, quantity, unit, price.
const PROPOSED: [(&str, &str, f64, &str, i64); 5] = [
    ("LAIT DEMI ECREME 1L", "Lait demi ecreme", 1.0, "L", 115),
    (
        "PAIN DE MIE COMPLET",
        "Pain de mie complet",
        1.0,
        "unité",
        189,
    ),
    ("YAOURT NATURE X4", "Yaourt nature", 4.0, "unité", 230),
    ("CAFE MOULU 250G", "Cafe moulu", 250.0, "g", 349),
    ("POMMES GOLDEN", "Pommes golden", 0.812, "kg", 203),
];

/// A PNG picture and a PDF of the ticket each give its lines, a stored
/// `receipts` row not imported yet and its object — and nothing in the
/// stock or the budget.
#[sqlx::test]
#[serial]
async fn a_png_and_a_pdf_ticket_give_their_proposed_lines(db: PgPool) {
    let test = "a_png_and_a_pdf_ticket_give_their_proposed_lines";
    let Some(router) = router_with_minio(&db, test) else {
        return;
    };
    let (s3, bucket) = real_minio_from_env().unwrap();
    let (cookie, group) = family(&router, &db, "tickets").await;
    for (name, mime) in [
        ("receipt.png", "image/png"),
        ("receipt-text.pdf", "application/pdf"),
    ] {
        let file = fixture(name);
        let res = upload(&router, &cookie, &group, name, &file).await;
        assert_status(&res, StatusCode::CREATED);
        let analysis: ReceiptAnalysis = serde_json::from_value(json_body(res).await).unwrap();
        assert_eq!(
            analysis.store.as_deref(),
            Some("SUPERMARCHE DU CENTRE"),
            "{name}"
        );
        assert_eq!(analysis.purchased_on.unwrap().to_string(), "2026-11-28");
        assert_eq!(analysis.total_cents, Some(1086));
        assert_eq!(analysis.total_mismatch, None);
        assert_eq!(analysis.unreadable_lines, 0);
        assert!(analysis.unreadable.is_empty(), "{name}");
        let read: Vec<_> = analysis
            .lines
            .iter()
            .map(|l| {
                (
                    l.label.as_str(),
                    l.name.as_str(),
                    l.quantity,
                    l.unit.as_str(),
                    l.price_cents,
                )
            })
            .collect();
        assert_eq!(read, PROPOSED, "{name}");
        let lait = &analysis.lines[0];
        assert_eq!(lait.category.as_deref(), Some("en:semi-skimmed-milks"));
        assert_eq!(lait.category_label.as_deref(), Some("Laits demi-écrémés"));
        // The type the review proposes (#1136): the category, no link yet.
        let proposed = lait.item_type.as_ref().unwrap();
        assert_eq!(
            (
                proposed.tag.as_str(),
                proposed.label.as_str(),
                proposed.from_link
            ),
            ("en:semi-skimmed-milks", "Laits demi-écrémés", false)
        );
        assert_eq!(lait.unmatched_category, None);
        assert_eq!(serde_json::to_value(lait.confidence).unwrap(), "exact");
        assert!(analysis.lines.iter().all(|l| l.stock_item.is_none()));
        assert!(analysis
            .lines
            .iter()
            .all(|l| serde_json::to_value(l.mode).unwrap() == "new"));

        let (key, stored_mime, size, store, imported): (
            String,
            String,
            i64,
            Option<String>,
            Option<chrono::DateTime<chrono::Utc>>,
        ) = sqlx::query_as(
            "SELECT storage_key, mime_type, size_bytes, store_name, imported_at
                 FROM receipts WHERE id = $1 AND group_id = $2::uuid",
        )
        .bind(analysis.receipt_id)
        .bind(&group)
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(stored_mime, mime);
        assert_eq!(size, file.len() as i64);
        assert_eq!(store.as_deref(), Some("SUPERMARCHE DU CENTRE"));
        assert!(imported.is_none());
        let object = s3
            .get_object()
            .bucket(&bucket)
            .key(&key)
            .send()
            .await
            .unwrap();
        assert_eq!(
            object.body.collect().await.unwrap().into_bytes().as_ref(),
            &file[..]
        );
    }
    assert_eq!(receipts_rows(&db).await, 2);
    assert_eq!(stock_and_budget_rows(&db).await, (0, 0));
}

/// The lines of a ticket that cannot be read whole come back as printed,
/// in ticket order, next to their count (#1121); the lines read whole are
/// proposed as usual.
#[sqlx::test]
#[serial]
async fn the_unreadable_lines_come_back_in_ticket_order(db: PgPool) {
    let test = "the_unreadable_lines_come_back_in_ticket_order";
    let Some(router) = router_with_minio(&db, test) else {
        return;
    };
    let (cookie, group) = family(&router, &db, "illisible").await;
    let name = "receipt-unreadable.pdf";
    let res = upload(&router, &cookie, &group, name, &fixture(name)).await;
    assert_status(&res, StatusCode::CREATED);
    let body = json_body(res).await;
    // The salad's price misread (`1,1O`), the cheese never priced.
    assert_eq!(
        body["unreadable"],
        json!(["SALADE BATAVIA             1,1O", "FROMAGE RAPE"])
    );
    assert_eq!(body["unreadable_lines"], 2);
    let analysis: ReceiptAnalysis = serde_json::from_value(body).unwrap();
    assert_eq!(analysis.unreadable_lines, analysis.unreadable.len());
    let labels: Vec<_> = analysis.lines.iter().map(|l| l.label.as_str()).collect();
    assert_eq!(labels, ["LAIT DEMI ECREME 1L", "PAIN DE MIE COMPLET"]);
    assert_eq!(analysis.total_cents, Some(304));
    assert_eq!(analysis.total_mismatch, None);

    // A client built before `unreadable` and `ticket_discount_cents`
    // (#1118) still reads the same answer: the fields it does not know are
    // ignored.
    let res = upload(&router, &cookie, &group, name, &fixture(name)).await;
    assert_status(&res, StatusCode::CREATED);
    let old: ReceiptAnalysisBefore1118 = serde_json::from_value(json_body(res).await).unwrap();
    assert_eq!(old.unreadable_lines, 2);
    assert_eq!(old.total_cents, Some(304));
    assert_eq!(old.lines.len(), 2);
}

/// `ReceiptAnalysis` as the shared DTO declared it before #1118: no
/// `unreadable`, no `ticket_discount_cents`.
#[derive(serde::Deserialize)]
#[allow(dead_code)]
struct ReceiptAnalysisBefore1118 {
    receipt_id: Uuid,
    #[serde(default)]
    store: Option<String>,
    #[serde(default)]
    purchased_on: Option<chrono::NaiveDate>,
    #[serde(default)]
    total_cents: Option<i64>,
    #[serde(default)]
    total_mismatch: Option<i64>,
    unreadable_lines: usize,
    lines: Vec<ReceiptLine>,
}

/// Today's DTO reads an answer that carries no `unreadable` (#1118,
/// #1103): an API older than the field answers that way.
#[test]
fn an_answer_without_the_unreadable_lines_still_reads() {
    let analysis: ReceiptAnalysis = serde_json::from_value(json!({
        "receipt_id": Uuid::nil(),
        "unreadable_lines": 0,
        "lines": [],
    }))
    .unwrap();
    assert!(analysis.unreadable.is_empty());
}

/// A ticket's article already in stock under the same name and unit is
/// proposed as a merge into that line, as the reception does; the same
/// name in another unit is not.
#[sqlx::test]
#[serial]
async fn an_article_already_in_stock_is_proposed_as_a_merge(db: PgPool) {
    let test = "an_article_already_in_stock_is_proposed_as_a_merge";
    let Some(router) = router_with_minio(&db, test) else {
        return;
    };
    let (cookie, group) = family(&router, &db, "merge").await;
    let mut stock = Vec::new();
    for (name, unit) in [
        ("Lait demi écrémé", "L"),
        ("lait demi ecreme", "L"),
        ("Cafe moulu", "kg"),
    ] {
        let res = call(
            &router,
            Method::POST,
            &format!("/groups/{group}/stock-items"),
            Some(&cookie),
            Some(json!({"name": name, "quantity": 1.0, "unit": unit})),
        )
        .await;
        assert_status(&res, StatusCode::CREATED);
        stock.push(
            json_body(res).await["id"]
                .as_str()
                .unwrap()
                .parse::<Uuid>()
                .unwrap(),
        );
    }

    let res = upload(
        &router,
        &cookie,
        &group,
        "receipt.png",
        &fixture("receipt.png"),
    )
    .await;
    assert_status(&res, StatusCode::CREATED);
    let analysis: ReceiptAnalysis = serde_json::from_value(json_body(res).await).unwrap();
    let modes: Vec<_> = analysis
        .lines
        .iter()
        .map(|l| {
            (
                serde_json::to_value(l.mode).unwrap(),
                l.stock_item.as_ref().map(|s| s.id),
            )
        })
        .collect();
    // « lait demi ecreme » is the same name as the line read; « Lait demi
    // écrémé », with its accents, is not (`merge_target` compares in lower
    // case). The coffee is in grams on the ticket, in kilograms in stock.
    assert_eq!(modes[0], (json!("merge"), Some(stock[1])));
    assert_eq!(modes[3], (json!("new"), None));
    // Nothing written to the stock: the line keeps its quantity.
    let quantity: f64 = sqlx::query_scalar("SELECT quantity FROM stock_items WHERE id = $1")
        .bind(stock[1])
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(quantity, 1.0);
}

/// A file that is no picture nor PDF is refused 400 with its code, and
/// nothing is stored.
#[sqlx::test]
#[serial]
async fn a_file_that_is_no_picture_is_refused_with_its_code(db: PgPool) {
    let router = test_router(db.clone());
    let (cookie, group) = family(&router, &db, "types").await;
    for (name, bytes) in [
        ("ticket.txt", b"TOTAL 10,86".to_vec()),
        ("ticket.html", b"<html><body>TOTAL</body></html>".to_vec()),
        ("ticket.gif", b"GIF89a\x01\0\x01\0\x80\0\0".to_vec()),
    ] {
        let res = upload(&router, &cookie, &group, name, &bytes).await;
        assert_status(&res, StatusCode::BAD_REQUEST);
        assert_eq!(
            json_body(res).await,
            json!({"error": "unsupported_file_type"}),
            "{name}"
        );
    }
    assert_eq!(receipts_rows(&db).await, 0);
}

/// Past the attachments' cap, 413 — whether the handler counts the bytes
/// or the route's body limit cuts them.
#[sqlx::test]
#[serial]
async fn a_file_past_the_cap_is_413(db: PgPool) {
    let router = test_router(db.clone());
    let (cookie, group) = family(&router, &db, "large").await;
    assert_eq!(
        MAX_FILE_BYTES,
        manage_our_home::storage::MAX_ATTACHMENT_SIZE_BYTES
    );
    let mut png = fixture("receipt.png");
    for size in [MAX_FILE_BYTES + 1, MAX_FILE_BYTES + 256 * 1024] {
        png.resize(size, 0);
        let res = upload(&router, &cookie, &group, "receipt.png", &png).await;
        assert_status(&res, StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(
            json_body(res).await,
            json!({"error": "file_too_large"}),
            "{size}"
        );
    }
    assert_eq!(receipts_rows(&db).await, 0);
}

/// Someone outside the family is refused before the body is read.
#[sqlx::test]
#[serial]
async fn a_non_member_is_refused(db: PgPool) {
    let router = test_router(db.clone());
    let (_, group) = family(&router, &db, "owner").await;
    let (stranger, _) = family(&router, &db, "stranger").await;
    let res = upload(
        &router,
        &stranger,
        &group,
        "receipt.png",
        &fixture("receipt.png"),
    )
    .await;
    assert_status(&res, StatusCode::FORBIDDEN);
    let res = upload(
        &router,
        &stranger,
        &Uuid::new_v4().to_string(),
        "receipt.png",
        &fixture("receipt.png"),
    )
    .await;
    assert_status(&res, StatusCode::FORBIDDEN);
    let anonymous = call(&router, Method::POST, &uri(&group), None, None).await;
    assert_status(&anonymous, StatusCode::UNAUTHORIZED);
    assert_eq!(receipts_rows(&db).await, 0);
}

/// Ten readings an hour per member, whatever their outcome; the eleventh
/// is 429, and another member keeps theirs.
#[sqlx::test]
#[serial]
async fn the_eleventh_reading_of_the_hour_is_429(db: PgPool) {
    let router = test_router(db.clone());
    let (cookie, group) = family(&router, &db, "limited").await;
    let (other, other_group) = family(&router, &db, "unlimited").await;
    for i in 0..10 {
        let res = upload(&router, &cookie, &group, "a.txt", b"not a ticket").await;
        assert_status(&res, StatusCode::BAD_REQUEST);
        let _ = i;
    }
    let res = upload(
        &router,
        &cookie,
        &group,
        "receipt.png",
        &fixture("receipt.png"),
    )
    .await;
    assert_status(&res, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(json_body(res).await, json!({"error": "too_many_attempts"}));
    let res = upload(&router, &other, &other_group, "a.txt", b"not a ticket").await;
    assert_status(&res, StatusCode::BAD_REQUEST);
}

/// One reading at a time per process: while one goes, 503 with
/// `Retry-After`, nothing stored and no reading of the member's budget
/// spent.
#[sqlx::test]
#[serial]
async fn a_reading_while_another_goes_is_503_and_spends_nothing(db: PgPool) {
    let router = test_router(db.clone());
    let (cookie, group) = family(&router, &db, "busy").await;
    let held = ocr::Reading::try_start().unwrap();
    for _ in 0..11 {
        let res = upload(
            &router,
            &cookie,
            &group,
            "receipt.png",
            &fixture("receipt.png"),
        )
        .await;
        assert_status(&res, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            res.headers()[header::RETRY_AFTER],
            ocr::TIME_BUDGET.as_secs().to_string().as_str()
        );
        assert_eq!(json_body(res).await, json!({"error": "ocr_busy"}));
    }
    drop(held);
    let res = upload(&router, &cookie, &group, "a.txt", b"not a ticket").await;
    assert_status(&res, StatusCode::BAD_REQUEST);
    assert_eq!(receipts_rows(&db).await, 0);
}

/// What the API writes to its logs, at every level.
#[derive(Clone)]
struct Buffer(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Buffer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The text read is neither logged nor returned whole, and the file is in
/// no log: neither a reading that succeeds nor one that is refused writes
/// a word of the ticket, nor a byte of the file, to the logs.
#[sqlx::test]
#[serial]
async fn neither_the_text_read_nor_the_file_reach_the_logs(db: PgPool) {
    let test = "neither_the_text_read_nor_the_file_reach_the_logs";
    let Some(router) = router_with_minio(&db, test) else {
        return;
    };
    let (cookie, group) = family(&router, &db, "quiet").await;

    let buffer = Buffer(Arc::new(Mutex::new(Vec::new())));
    let writer = buffer.clone();
    // The process-wide subscriber, so that what runs in another task or on
    // a blocking thread is seen too.
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .init();
    let mut answers = Vec::new();
    for (name, expected) in [
        ("receipt.png", StatusCode::CREATED),
        ("receipt-text.pdf", StatusCode::CREATED),
        ("receipt-unreadable.pdf", StatusCode::CREATED),
        ("receipt-encrypted.pdf", StatusCode::UNPROCESSABLE_ENTITY),
    ] {
        let res = upload(&router, &cookie, &group, name, &fixture(name)).await;
        assert_status(&res, expected);
        answers.push(serde_json::to_string(&json_body(res).await).unwrap());
    }
    // The three readings are stored; the refused one (422) left no row.
    assert_eq!(receipts_rows(&db).await, 3);
    let logs = String::from_utf8_lossy(&buffer.0.lock().unwrap()).into_owned();
    assert!(!logs.is_empty(), "the subscriber saw nothing");
    // Words of the ticket's articles, its header and its total, and what a
    // dump of the PNG or the PDF would show.
    for word in [
        "LAIT",
        "PAIN DE MIE",
        "YAOURT",
        "CAFE",
        "POMMES",
        // The lines the answer gives back unread (#1121).
        "SALADE",
        "FROMAGE",
        "SUPERMARCHE",
        "TOTAL",
        "IHDR",
        "%PDF",
        "Courier",
    ] {
        assert!(!logs.contains(word), "{word:?} in the logs");
    }
    // The answer gives the articles' labels, the store and the lines of
    // articles it could not read, never the ticket's other lines: its total
    // line is not one of them.
    for answer in &answers {
        assert!(!answer.contains("TOTAL"), "{answer}");
    }
}

// -- Import (#1041) -----------------------------------------------------------

/// A router on the real MinIO, readers or not: the import reads no file.
fn router_on_minio(db: &PgPool, test: &str) -> Option<(axum::Router, aws_sdk_s3::Client, String)> {
    let Some((s3, bucket)) = real_minio_from_env() else {
        eprintln!(
            "skipping {test}: no MINIO_ENDPOINT/ACCESS_KEY/SECRET_KEY/BUCKET in the environment"
        );
        return None;
    };
    let router = test_router_with_storage(
        db.clone(),
        manage_our_home::storage::Storage::new(s3.clone(), bucket.clone()),
    );
    Some((router, s3, bucket))
}

/// A ticket of `group` read and not imported, uploaded by `name`'s account
/// (`family`), as `POST /groups/{id}/receipts` stores it: its id and its
/// storage key. The object itself is not written.
async fn stored_receipt(
    db: &PgPool,
    group: &str,
    name: &str,
    purchased_on: Option<chrono::NaiveDate>,
) -> (Uuid, String) {
    let key = format!("receipts/{group}/{}", Uuid::new_v4());
    let id = sqlx::query_scalar(
        "INSERT INTO receipts (group_id, uploaded_by, storage_key, mime_type, size_bytes, store_name, purchased_on)
         SELECT $1::uuid, id, $2, 'image/png', 4, 'SUPERMARCHE DU CENTRE', $3 FROM users WHERE email = $4
         RETURNING id",
    )
    .bind(group)
    .bind(&key)
    .bind(purchased_on)
    .bind(format!("{name}@example.test"))
    .fetch_one(db)
    .await
    .unwrap();
    (id, key)
}

async fn import(
    router: &axum::Router,
    cookie: &str,
    group: &str,
    receipt: Uuid,
    body: serde_json::Value,
) -> axum::http::Response<axum::body::Body> {
    call(
        router,
        Method::POST,
        &format!("/groups/{group}/receipts/{receipt}/import"),
        Some(cookie),
        Some(body),
    )
    .await
}

/// The ticket's `imported_at`: `None` once its row is deleted, `Some(None)`
/// for a ticket not imported.
async fn receipt_state(
    db: &PgPool,
    receipt: Uuid,
) -> Option<Option<chrono::DateTime<chrono::Utc>>> {
    sqlx::query_scalar("SELECT imported_at FROM receipts WHERE id = $1")
        .bind(receipt)
        .fetch_optional(db)
        .await
        .unwrap()
}

async fn stock_line(
    router: &axum::Router,
    cookie: &str,
    group: &str,
    body: serde_json::Value,
) -> Uuid {
    let res = call(
        router,
        Method::POST,
        &format!("/groups/{group}/stock-items"),
        Some(cookie),
        Some(body),
    )
    .await;
    assert_status(&res, StatusCode::CREATED);
    json_body(res).await["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap()
}

/// The stock, by name: name, quantity, unit, category.
async fn stock_rows(db: &PgPool) -> Vec<(String, f64, String, Option<String>)> {
    sqlx::query_as("SELECT name, quantity, unit, category FROM stock_items ORDER BY name")
        .fetch_all(db)
        .await
        .unwrap()
}

/// Imported without `to_budget`: the lines enter the stock — merged into
/// the line of the same name and unit, or made lines of their own with
/// their category and date — an excluded line is not written, no expense
/// is, and the ticket is deleted, its object and its row: a second import
/// is then a 404.
#[sqlx::test]
#[serial]
async fn imported_to_the_stock_alone_the_ticket_is_deleted(db: PgPool) {
    let test = "imported_to_the_stock_alone_the_ticket_is_deleted";
    let Some((router, s3, bucket)) = router_on_minio(&db, test) else {
        return;
    };
    let (cookie, group) = family(&router, &db, "stock-only").await;
    let milk = stock_line(
        &router,
        &cookie,
        &group,
        json!({"name": "Lait demi ecreme", "quantity": 1.0, "unit": "L"}),
    )
    .await;
    let (receipt, key) = stored_receipt(&db, &group, "stock-only", None).await;
    manage_our_home::storage::Storage::new(s3.clone(), bucket.clone())
        .put_object(&key, bytes::Bytes::from_static(b"\x89PNG"), "image/png")
        .await
        .unwrap();

    let res = import(
        &router,
        &cookie,
        &group,
        receipt,
        json!({"lines": [
            {"name": "Lait demi ecreme", "quantity": 2.0, "unit": "L", "price_cents": 230},
            {"name": "Sac cabas", "quantity": 1.0, "excluded": true},
            {"name": " Pain de mie complet ", "quantity": 1.0, "category": "Boulangerie",
             "expires_on": "2026-12-10", "price_cents": 189},
        ]}),
    )
    .await;
    assert_status(&res, StatusCode::OK);
    let answer = json_body(res).await;
    assert_eq!(answer["kept"], false);
    let lines = answer["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["index"], 0);
    assert_eq!(lines[0]["mode"], "merge");
    assert_eq!(lines[0]["stock_item"]["id"], milk.to_string());
    assert_eq!(lines[1]["index"], 2);
    assert_eq!(lines[1]["mode"], "new");
    assert_eq!(lines[1]["stock_item"]["expires_on"], "2026-12-10");
    assert!(lines.iter().all(|l| l["budget_entry"].is_null()));

    assert_eq!(
        stock_rows(&db).await,
        [
            ("Lait demi ecreme".into(), 3.0, "L".into(), None),
            (
                "Pain de mie complet".into(),
                1.0,
                "unité".into(),
                Some("Boulangerie".into())
            ),
        ]
    );
    assert_eq!(stock_and_budget_rows(&db).await, (2, 0));
    assert_eq!(
        receipt_state(&db, receipt).await,
        None,
        "the row is deleted"
    );
    assert!(
        s3.head_object()
            .bucket(&bucket)
            .key(&key)
            .send()
            .await
            .is_err(),
        "the object is deleted"
    );

    let again = import(
        &router,
        &cookie,
        &group,
        receipt,
        json!({"lines": [{"name": "Pain", "quantity": 1.0}]}),
    )
    .await;
    assert_status(&again, StatusCode::NOT_FOUND);
    assert_eq!(stock_and_budget_rows(&db).await, (2, 0));
}

/// The object is deleted before the import commits: storage failing, the
/// import is refused and nothing of it is written — the ticket stays, not
/// imported.
#[sqlx::test]
#[serial]
async fn storage_failing_an_import_without_the_budget_writes_nothing(db: PgPool) {
    // The tests' default storage answers nothing (`common::test_state`).
    let router = test_router(db.clone());
    let (cookie, group) = family(&router, &db, "storage-down").await;
    let (receipt, _) = stored_receipt(&db, &group, "storage-down", None).await;
    let res = import(
        &router,
        &cookie,
        &group,
        receipt,
        json!({"lines": [{"name": "Pain", "quantity": 1.0}]}),
    )
    .await;
    assert_status(&res, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(stock_and_budget_rows(&db).await, (0, 0));
    assert_eq!(receipt_state(&db, receipt).await, Some(None));
}

/// `(name, amount_cents, spent_at, category_id, paid_by, receipt_id)`.
type EntryRow = (
    String,
    i64,
    chrono::NaiveDate,
    Option<Uuid>,
    Option<Uuid>,
    Option<Uuid>,
);

/// Every expense, by name.
async fn entry_rows(db: &PgPool) -> Vec<EntryRow> {
    sqlx::query_as(
        "SELECT name, amount_cents, spent_at, category_id, paid_by, receipt_id
         FROM budget_entries ORDER BY name",
    )
    .fetch_all(db)
    .await
    .unwrap()
}

async fn user_id(db: &PgPool, name: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(format!("{name}@example.test"))
        .fetch_one(db)
        .await
        .unwrap()
}

async fn budget_category(
    router: &axum::Router,
    cookie: &str,
    group: &str,
    body: serde_json::Value,
) -> Uuid {
    let res = call(
        router,
        Method::POST,
        &format!("/groups/{group}/budget-categories"),
        Some(cookie),
        Some(body),
    )
    .await;
    assert_status(&res, StatusCode::CREATED);
    json_body(res).await["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap()
}

/// With `to_budget`: the stock as without, and one expense per line priced
/// above 0 — its amount the line's cents exactly, dated the ticket's day,
/// in its budget category, paid by the payer named, `receipt_id` set. The
/// ticket is kept, `imported_at` set, and a second import is a 409 that
/// writes nothing.
#[sqlx::test]
#[serial]
async fn imported_to_the_budget_each_priced_line_is_an_expense(db: PgPool) {
    let router = test_router(db.clone());
    let (cookie, group) = family(&router, &db, "budget").await;
    let owner = user_id(&db, "budget").await;
    let food = budget_category(
        &router,
        &cookie,
        &group,
        json!({"name": "Alimentation", "color": "blue"}),
    )
    .await;
    let day = chrono::NaiveDate::from_ymd_opt(2026, 11, 28).unwrap();
    let (receipt, _) = stored_receipt(&db, &group, "budget", Some(day)).await;

    let body = json!({
        "to_budget": true,
        "paid_by": owner,
        "lines": [
            {"name": "Lait demi ecreme", "quantity": 1.0, "unit": "L", "price_cents": 115,
             "budget_category_id": food},
            {"name": "Pommes golden", "quantity": 0.812, "unit": "kg", "price_cents": 203},
            {"name": "Sac offert", "quantity": 1.0, "price_cents": 0},
            {"name": "Bon de réduction", "quantity": 1.0},
            {"name": "Café moulu", "quantity": 250.0, "unit": "g", "price_cents": 349,
             "excluded": true},
        ],
    });
    let res = import(&router, &cookie, &group, receipt, body.clone()).await;
    assert_status(&res, StatusCode::OK);
    let answer = json_body(res).await;
    assert_eq!(answer["kept"], true);
    let lines = answer["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[0]["budget_entry"]["amount"], 1.15);
    assert_eq!(lines[0]["budget_entry"]["category_id"], food.to_string());
    assert!(lines[2]["budget_entry"].is_null());
    assert!(lines[3]["budget_entry"].is_null());

    assert_eq!(
        entry_rows(&db).await,
        [
            (
                "Lait demi ecreme".into(),
                115,
                day,
                Some(food),
                Some(owner),
                Some(receipt)
            ),
            (
                "Pommes golden".into(),
                203,
                day,
                None,
                Some(owner),
                Some(receipt)
            ),
        ]
    );
    assert_eq!(stock_and_budget_rows(&db).await, (4, 2));
    assert!(receipt_state(&db, receipt).await.unwrap().is_some());

    let again = import(&router, &cookie, &group, receipt, body).await;
    assert_status(&again, StatusCode::CONFLICT);
    assert_eq!(
        json_body(again).await,
        json!({"error": "receipt_already_imported"})
    );
    assert_eq!(stock_and_budget_rows(&db).await, (4, 2));
}

/// #1103: the ticket's discount comes off the expenses in proportion to
/// their amounts, no expense of its own: they add up to what was paid. A
/// discount above 0 is refused, and nothing is written.
#[sqlx::test]
#[serial]
async fn the_ticket_discount_comes_off_the_expenses(db: PgPool) {
    let router = test_router(db.clone());
    let (cookie, group) = family(&router, &db, "remise").await;
    let (receipt, _) = stored_receipt(&db, &group, "remise", None).await;
    let lines = json!([
        {"name": "Lait", "quantity": 1.0, "unit": "L", "price_cents": 115},
        {"name": "Pommes", "quantity": 1.0, "unit": "kg", "price_cents": 203},
    ]);

    let res = import(
        &router,
        &cookie,
        &group,
        receipt,
        json!({"to_budget": true, "ticket_discount_cents": 30, "lines": lines}),
    )
    .await;
    assert_status(&res, StatusCode::BAD_REQUEST);
    assert_eq!(
        json_body(res).await,
        json!({"error": "ticket_discount_must_be_negative"})
    );
    assert_eq!(stock_and_budget_rows(&db).await, (0, 0));

    let res = import(
        &router,
        &cookie,
        &group,
        receipt,
        json!({"to_budget": true, "ticket_discount_cents": -30, "lines": lines}),
    )
    .await;
    assert_status(&res, StatusCode::OK);
    // 318 cents less 30: 10,85 and 19,15 floored, the last cent to Lait.
    let amounts: Vec<(String, i64)> = entry_rows(&db)
        .await
        .into_iter()
        .map(|row| (row.0, row.1))
        .collect();
    assert_eq!(amounts, [("Lait".into(), 104), ("Pommes".into(), 184)]);
}

/// #1042: a ticket imported to the budget stays while an expense names it,
/// however old its import. One imported without a single priced line names
/// none: the retention purge takes it once its import is past 30 days, not
/// before; the stock written from it stays. (Since #1045, the delete of a
/// ticket's last expense takes the ticket at once: see below.)
#[sqlx::test]
#[serial]
async fn a_ticket_without_an_expense_goes_30_days_after_its_import(db: PgPool) {
    let router = test_router(db.clone());
    let (cookie, group) = family(&router, &db, "spent").await;
    let owner = user_id(&db, "spent").await;
    let (receipt, _) = stored_receipt(&db, &group, "spent", None).await;
    let (named, _) = stored_receipt(&db, &group, "spent", None).await;
    for (ticket, price) in [(receipt, json!(null)), (named, json!(189))] {
        let res = import(
            &router,
            &cookie,
            &group,
            ticket,
            json!({
                "to_budget": true,
                "paid_by": owner,
                "lines": [{"name": "Pain", "quantity": 1.0, "price_cents": price}],
            }),
        )
        .await;
        assert_status(&res, StatusCode::OK);
    }
    assert_eq!(stock_and_budget_rows(&db).await, (1, 1));

    // The purge's object deletion fails on this storage and is only logged:
    // the rows are what is asserted.
    let storage = common::test_state(db.clone()).storage;
    let days_on = |days: i64| RetentionCutoffs::at(Utc::now() + Duration::days(days));
    let none = ReceiptPurgeCounts::default();

    assert_eq!(
        purge_receipts(&db, &storage, days_on(29)).await.unwrap(),
        none
    );
    assert!(receipt_state(&db, receipt).await.is_some(), "29 days on");

    assert_eq!(
        purge_receipts(&db, &storage, days_on(31)).await.unwrap(),
        ReceiptPurgeCounts {
            pending: 0,
            unspent: 1
        }
    );
    assert_eq!(receipt_state(&db, receipt).await, None, "31 days on");
    assert!(
        receipt_state(&db, named).await.is_some(),
        "named by an expense"
    );
    assert_eq!(stock_and_budget_rows(&db).await, (1, 1));
}

/// One line refused refuses the import, wherever it stands and whatever
/// refuses it: a quantity, a price, a merge with nothing to merge into, a
/// budget category of another family; so does a payer outside the family.
/// Nothing is written, and the ticket stays to import.
#[sqlx::test]
#[serial]
async fn one_invalid_line_writes_nothing(db: PgPool) {
    let router = test_router(db.clone());
    let (cookie, group) = family(&router, &db, "invalid").await;
    let (other_cookie, other_group) = family(&router, &db, "elsewhere").await;
    let foreign = budget_category(
        &router,
        &other_cookie,
        &other_group,
        json!({"name": "Ailleurs", "color": "blue"}),
    )
    .await;
    let stranger = user_id(&db, "elsewhere").await;
    let (receipt, _) = stored_receipt(&db, &group, "invalid", None).await;
    let good = json!({"name": "Pain", "quantity": 1.0, "price_cents": 189});

    for (bad, to_budget, status, answer) in [
        (
            json!({"name": "Lait", "quantity": 0.0, "price_cents": 115}),
            false,
            StatusCode::BAD_REQUEST,
            json!({"error": "quantity_must_be_positive"}),
        ),
        (
            json!({"name": "Lait", "quantity": 1.0, "price_cents": -115}),
            true,
            StatusCode::BAD_REQUEST,
            json!({"error": "amount_must_be_non_negative"}),
        ),
        (
            json!({"name": "Lait", "quantity": 1.0, "mode": "merge"}),
            true,
            StatusCode::CONFLICT,
            json!({"error": "no_stock_to_merge"}),
        ),
        (
            json!({"name": "Lait", "quantity": 1.0, "price_cents": 115,
                   "budget_category_id": foreign}),
            true,
            StatusCode::NOT_FOUND,
            json!({"error": "not_found"}),
        ),
    ] {
        let res = import(
            &router,
            &cookie,
            &group,
            receipt,
            json!({"to_budget": to_budget, "lines": [good, bad]}),
        )
        .await;
        assert_status(&res, status);
        assert_eq!(json_body(res).await, answer);
    }
    let res = import(
        &router,
        &cookie,
        &group,
        receipt,
        json!({"to_budget": true, "paid_by": stranger, "lines": [good]}),
    )
    .await;
    assert_status(&res, StatusCode::BAD_REQUEST);
    assert_eq!(
        json_body(res).await,
        json!({"error": "paid_by_not_a_member"})
    );

    assert_eq!(stock_and_budget_rows(&db).await, (0, 0));
    assert_eq!(receipt_state(&db, receipt).await, Some(None));
}

/// The family's links (#903), by key: key, name, type, last set.
async fn link_rows(db: &PgPool) -> Vec<(String, String, String, chrono::DateTime<Utc>)> {
    sqlx::query_as("SELECT name_key, name, tag, updated_at FROM ingredient_links ORDER BY name_key")
        .fetch_all(db)
        .await
        .unwrap()
}

async fn put_link(router: &axum::Router, cookie: &str, group: &str, name: &str, tag: &str) {
    let res = call(
        router,
        Method::PUT,
        &format!("/groups/{group}/ingredient-links/{name}"),
        Some(cookie),
        Some(json!({"tag": tag})),
    )
    .await;
    assert_status(&res, StatusCode::OK);
}

/// The type of each line (#1136) is written as its name's link, as the
/// article forms write it (#1135): a new link made, another type replaced,
/// a link already pointing to its type left as it is; a line without a
/// type leaves its name's link alone, and a line left out is not read.
#[sqlx::test]
#[serial]
async fn each_line_s_type_is_written_as_its_name_s_link(db: PgPool) {
    let router = test_router(db.clone());
    let (cookie, group) = family(&router, &db, "types").await;
    for (name, tag) in [
        ("Lessive", "non-food"),
        ("Riz", "en:pastas"),
        ("Lait", "en:milks"),
    ] {
        put_link(&router, &cookie, &group, name, tag).await;
    }
    let before = link_rows(&db).await;
    let (receipt, _) = stored_receipt(&db, &group, "types", None).await;
    let res = import(
        &router,
        &cookie,
        &group,
        receipt,
        json!({"to_budget": true, "lines": [
            {"name": "lessive", "quantity": 1.0, "item_type": "non-food"},
            {"name": "Riz", "quantity": 1.0, "item_type": "en:basmati-rices"},
            {"name": "Spaghetti", "quantity": 1.0, "item_type": "en:spaghetti"},
            {"name": "Lait", "quantity": 1.0},
            {"name": "Piles", "quantity": 1.0, "item_type": "en:not-a-category",
             "excluded": true},
        ]}),
    )
    .await;
    assert_status(&res, StatusCode::OK);
    assert_eq!(stock_and_budget_rows(&db).await, (4, 0));
    let after = link_rows(&db).await;
    let row = |rows: &[(String, String, String, chrono::DateTime<Utc>)], name: &str| {
        rows.iter()
            .find(|r| r.1.eq_ignore_ascii_case(name))
            .cloned()
            .unwrap_or_else(|| panic!("no link for {name}: {rows:?}"))
    };
    assert_eq!(after.len(), 4, "{after:?}");
    // Already `non-food`: untouched, its name and date as they were.
    assert_eq!(row(&after, "Lessive"), row(&before, "Lessive"));
    assert_eq!(row(&after, "Riz").2, "en:basmati-rices");
    assert_eq!(row(&after, "Spaghetti").2, "en:spaghetti");
    assert_eq!(row(&after, "Lait"), row(&before, "Lait"));
}

/// A type no link takes refuses the import (400 with the link's code), as
/// a new name past the family's bound of links does (409): nothing is
/// written, neither the stock nor a link. A name already linked is no new
/// link: at the bound, retyping it imports.
#[sqlx::test]
#[serial]
async fn a_type_refused_writes_nothing(db: PgPool) {
    let router = test_router(db.clone());
    let (cookie, group) = family(&router, &db, "types-refused").await;
    let (receipt, _) = stored_receipt(&db, &group, "types-refused", None).await;
    let res = import(
        &router,
        &cookie,
        &group,
        receipt,
        json!({"to_budget": true, "lines": [
            {"name": "Pain", "quantity": 1.0, "item_type": "en:pastas"},
            {"name": "Lait", "quantity": 1.0, "item_type": "en:not-a-category"},
        ]}),
    )
    .await;
    assert_status(&res, StatusCode::BAD_REQUEST);
    assert_eq!(json_body(res).await, json!({"error": "unknown_tag"}));
    assert_eq!(stock_and_budget_rows(&db).await, (0, 0));
    assert!(link_rows(&db).await.is_empty());

    // The family at its bound, `Riz` among its links.
    put_link(&router, &cookie, &group, "Riz", "en:pastas").await;
    let limit = manage_our_home::stocks::ingredient_links::LINKS_MAX;
    sqlx::query(
        "INSERT INTO ingredient_links (group_id, name_key, name, tag, created_by)
         SELECT $1::uuid, 'lien ' || i, 'Lien ' || i, 'en:pastas', u.id
         FROM generate_series(2, $2) AS i, users u WHERE u.email = $3",
    )
    .bind(&group)
    .bind(limit)
    .bind("types-refused@example.test")
    .execute(&db)
    .await
    .unwrap();
    assert_eq!(link_rows(&db).await.len() as i64, limit);
    let res = import(
        &router,
        &cookie,
        &group,
        receipt,
        json!({"to_budget": true, "lines": [
            {"name": "Riz", "quantity": 1.0, "item_type": "en:basmati-rices"},
            {"name": "Spaghetti", "quantity": 1.0, "item_type": "en:spaghetti"},
        ]}),
    )
    .await;
    assert_status(&res, StatusCode::CONFLICT);
    assert_eq!(json_body(res).await, json!({"error": "link_limit_reached"}));
    assert_eq!(stock_and_budget_rows(&db).await, (0, 0));
    assert_eq!(receipt_state(&db, receipt).await, Some(None));
    let res = import(
        &router,
        &cookie,
        &group,
        receipt,
        json!({"to_budget": true, "lines": [
            {"name": "Riz", "quantity": 1.0, "item_type": "en:basmati-rices"},
            {"name": "Spaghetti", "quantity": 1.0},
        ]}),
    )
    .await;
    assert_status(&res, StatusCode::OK);
    assert_eq!(link_rows(&db).await.len() as i64, limit);
    assert!(link_rows(&db)
        .await
        .iter()
        .any(|r| r.1 == "Riz" && r.2 == "en:basmati-rices"));
}

/// The owner invites `member`'s account, which joins with the `standard`
/// role.
async fn join_as_standard(router: &axum::Router, owner: &str, member: &str, group: &str) {
    let invite = call(
        router,
        Method::POST,
        &format!("/groups/{group}/invitations"),
        Some(owner),
        Some(json!({})),
    )
    .await;
    assert_status(&invite, StatusCode::CREATED);
    let token = json_body(invite).await["token"]
        .as_str()
        .unwrap()
        .to_string();
    let accept = call(
        router,
        Method::POST,
        &format!("/groups/invitations/{token}/accept"),
        Some(member),
        None,
    )
    .await;
    assert_status(&accept, StatusCode::OK);
}

/// A member under the budget's threshold (a standard member, under the
/// default threshold) asking for `to_budget` is refused 403 before anything
/// is written, the stock included; the ticket stays to import.
#[sqlx::test]
#[serial]
async fn to_the_budget_without_its_access_is_403_and_writes_nothing(db: PgPool) {
    let router = test_router(db.clone());
    let (owner, group) = family(&router, &db, "threshold").await;
    let member = register_verify_login(&router, &db, "threshold-member@example.test").await;
    join_as_standard(&router, &owner, &member, &group).await;
    let (receipt, _) = stored_receipt(&db, &group, "threshold", None).await;

    let res = import(
        &router,
        &member,
        &group,
        receipt,
        json!({"to_budget": true,
               "lines": [{"name": "Pain", "quantity": 1.0, "price_cents": 189}]}),
    )
    .await;
    assert_status(&res, StatusCode::FORBIDDEN);
    assert_eq!(stock_and_budget_rows(&db).await, (0, 0));
    assert_eq!(receipt_state(&db, receipt).await, Some(None));
}

/// A ticket of another family is a 404, as an unknown one, and is left as
/// it is; someone outside the family is refused 403.
#[sqlx::test]
#[serial]
async fn a_ticket_of_another_family_is_404(db: PgPool) {
    let router = test_router(db.clone());
    let (owner, group) = family(&router, &db, "ours").await;
    let (other, other_group) = family(&router, &db, "theirs").await;
    let (theirs, _) = stored_receipt(&db, &other_group, "theirs", None).await;
    let body = json!({"to_budget": true,
                      "lines": [{"name": "Pain", "quantity": 1.0, "price_cents": 189}]});

    for receipt in [theirs, Uuid::new_v4()] {
        let res = import(&router, &owner, &group, receipt, body.clone()).await;
        assert_status(&res, StatusCode::NOT_FOUND);
    }
    let res = import(&router, &other, &group, theirs, body).await;
    assert_status(&res, StatusCode::FORBIDDEN);
    assert_eq!(stock_and_budget_rows(&db).await, (0, 0));
    assert_eq!(receipt_state(&db, theirs).await, Some(None));
}

/// The bodies of the budget alerts `cookie`'s account holds, sorted.
async fn budget_alerts(router: &axum::Router, cookie: &str) -> Vec<String> {
    let res = call(
        router,
        Method::GET,
        "/notifications?kind=budget_alert",
        Some(cookie),
        None,
    )
    .await;
    assert_status(&res, StatusCode::OK);
    let mut bodies: Vec<String> = json_body(res).await["notifications"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["body"].as_str().unwrap().to_string())
        .collect();
    bodies.sort();
    bodies
}

/// The expenses of an import alert as expenses created one by one (#536):
/// on a ticket of this month (no date read: today), a first line past 80 %
/// of the family's cap and past its category's, a second one reaching the
/// family's cap — each threshold once, the family's 100 % included, which
/// only the second expense crosses.
#[sqlx::test]
#[serial]
async fn the_expenses_of_an_import_alert_as_one_by_one(db: PgPool) {
    let router = test_router(db.clone());
    let (cookie, group) = family(&router, &db, "alerts").await;
    let res = call(
        &router,
        Method::PUT,
        &format!("/groups/{group}/budget-settings"),
        Some(&cookie),
        Some(json!({"monthly_cap": 10.0})),
    )
    .await;
    assert_status(&res, StatusCode::OK);
    let food = budget_category(
        &router,
        &cookie,
        &group,
        json!({"name": "Alimentation", "color": "blue", "monthly_cap": 5.0}),
    )
    .await;
    let (receipt, _) = stored_receipt(&db, &group, "alerts", None).await;

    let res = import(
        &router,
        &cookie,
        &group,
        receipt,
        json!({"to_budget": true, "lines": [
            {"name": "Rôti", "quantity": 1.0, "price_cents": 850, "budget_category_id": food},
            {"name": "Vin", "quantity": 1.0, "price_cents": 150},
        ]}),
    )
    .await;
    assert_status(&res, StatusCode::OK);
    let alerts = budget_alerts(&router, &cookie).await;
    assert_eq!(alerts.len(), 3, "{alerts:?}");
    for family in [
        "Les dépenses du mois atteignent 80 % du budget de la famille.",
        "Les dépenses du mois atteignent 100 % du budget de la famille.",
    ] {
        assert!(alerts.iter().any(|a| a == family), "{alerts:?}");
    }
    assert!(
        alerts.iter().any(|a| a.contains("Alimentation")),
        "{alerts:?}"
    );
    let sent: Vec<(Option<Uuid>, i16)> = sqlx::query_as(
        "SELECT category_id, threshold FROM budget_alerts
         ORDER BY threshold, category_id NULLS FIRST",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(sent, [(None, 80), (None, 100), (Some(food), 100)]);
}

// -- The ticket as the proof of its expenses (#1045) --------------------------

/// A ticket of the 28th of November imported to the budget from `lines`,
/// its object written to `storage`: its id, its key and its expenses' ids,
/// by name.
async fn ticket_with_expenses(
    router: &axum::Router,
    db: &PgPool,
    storage: &manage_our_home::storage::Storage,
    (cookie, group, name): (&str, &str, &str),
    lines: serde_json::Value,
) -> (Uuid, String, Vec<Uuid>) {
    let day = chrono::NaiveDate::from_ymd_opt(2026, 11, 28);
    let (receipt, key) = stored_receipt(db, group, name, day).await;
    storage
        .put_object(&key, bytes::Bytes::from_static(b"\x89PNG"), "image/png")
        .await
        .unwrap();
    let res = import(
        router,
        cookie,
        group,
        receipt,
        json!({"to_budget": true, "lines": lines}),
    )
    .await;
    assert_status(&res, StatusCode::OK);
    let entries: Vec<Uuid> =
        sqlx::query_scalar("SELECT id FROM budget_entries WHERE receipt_id = $1 ORDER BY name")
            .bind(receipt)
            .fetch_all(db)
            .await
            .unwrap();
    (receipt, key, entries)
}

async fn object_exists(s3: &aws_sdk_s3::Client, bucket: &str, key: &str) -> bool {
    s3.head_object()
        .bucket(bucket)
        .key(key)
        .send()
        .await
        .is_ok()
}

async fn delete_entry(
    router: &axum::Router,
    cookie: &str,
    group: &str,
    entry: Uuid,
) -> axum::http::Response<axum::body::Body> {
    call(
        router,
        Method::DELETE,
        &format!("/groups/{group}/budget-entries/{entry}"),
        Some(cookie),
        None,
    )
    .await
}

/// Two priced lines, « Pain » then « Lait ».
fn two_lines() -> serde_json::Value {
    json!([
        {"name": "Pain", "quantity": 1.0, "price_cents": 189},
        {"name": "Lait", "quantity": 1.0, "price_cents": 115},
    ])
}

/// An expense names its ticket (`receipt_id`); the ticket's store, day and
/// expenses, and its file, are served to whoever reaches the budget — the
/// file of its stored type, shown in the page under the ticket's name. A
/// member under the budget's threshold gets 404, as for an unknown expense;
/// someone outside the family 403; an expense without a ticket, or asked
/// for under another family, 404.
#[sqlx::test]
#[serial]
async fn the_ticket_of_an_expense_is_served_to_the_budget_only(db: PgPool) {
    let test = "the_ticket_of_an_expense_is_served_to_the_budget_only";
    let Some((router, s3, bucket)) = router_on_minio(&db, test) else {
        return;
    };
    let storage = manage_our_home::storage::Storage::new(s3, bucket);
    let (owner, group) = family(&router, &db, "proof").await;
    let (stranger, other_group) = family(&router, &db, "proof-other").await;
    let member = register_verify_login(&router, &db, "proof-member@example.test").await;
    join_as_standard(&router, &owner, &member, &group).await;
    let (receipt, _, entries) = ticket_with_expenses(
        &router,
        &db,
        &storage,
        (&owner, &group, "proof"),
        two_lines(),
    )
    .await;
    let (lait, pain) = (entries[0], entries[1]);

    let res = call(
        &router,
        Method::GET,
        &format!("/groups/{group}/budget-entries/{lait}"),
        Some(&owner),
        None,
    )
    .await;
    assert_status(&res, StatusCode::OK);
    assert_eq!(json_body(res).await["receipt_id"], receipt.to_string());

    let meta = format!("/groups/{group}/budget-entries/{lait}/receipt");
    let content = format!("{meta}/content");
    let res = call(&router, Method::GET, &meta, Some(&owner), None).await;
    assert_status(&res, StatusCode::OK);
    assert_eq!(
        json_body(res).await,
        json!({
            "id": receipt,
            "store_name": "SUPERMARCHE DU CENTRE",
            "purchased_on": "2026-11-28",
            "mime_type": "image/png",
            "filename": "ticket-28-11-2026.png",
            "content_url": content,
            "entries": [
                {"id": lait, "name": "Lait", "amount": 1.15},
                {"id": pain, "name": "Pain", "amount": 1.89},
            ],
        })
    );

    let res = call(&router, Method::GET, &content, Some(&owner), None).await;
    assert_status(&res, StatusCode::OK);
    let headers = res.headers().clone();
    assert_eq!(headers[header::CONTENT_TYPE], "image/png");
    assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(headers[header::CACHE_CONTROL], "private");
    assert!(
        headers[header::CONTENT_DISPOSITION]
            .to_str()
            .unwrap()
            .starts_with(r#"inline; filename="ticket-28-11-2026.png""#),
        "{headers:?}"
    );
    let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(&bytes[..], b"\x89PNG");

    // Under the budget's threshold, the 404 of an unknown expense; outside
    // the family, 403.
    for uri in [&meta, &content] {
        let res = call(&router, Method::GET, uri, Some(&member), None).await;
        assert_status(&res, StatusCode::NOT_FOUND);
        let res = call(&router, Method::GET, uri, Some(&stranger), None).await;
        assert_status(&res, StatusCode::FORBIDDEN);
    }

    // An expense written by hand has no ticket.
    let res = call(
        &router,
        Method::POST,
        &format!("/groups/{group}/budget-entries"),
        Some(&owner),
        Some(json!({"name": "Plombier", "amount": 80.0})),
    )
    .await;
    assert_status(&res, StatusCode::CREATED);
    let by_hand = json_body(res).await;
    assert!(by_hand["receipt_id"].is_null(), "{by_hand}");
    let by_hand = by_hand["id"].as_str().unwrap().to_string();
    for (cookie, uri) in [
        (
            &owner,
            format!("/groups/{group}/budget-entries/{by_hand}/receipt"),
        ),
        (
            &owner,
            format!("/groups/{group}/budget-entries/{by_hand}/receipt/content"),
        ),
        // This family's expense, asked for under another family.
        (
            &stranger,
            format!("/groups/{other_group}/budget-entries/{lait}/receipt"),
        ),
        (
            &stranger,
            format!("/groups/{other_group}/budget-entries/{lait}/receipt/content"),
        ),
    ] {
        let res = call(&router, Method::GET, &uri, Some(cookie), None).await;
        assert_status(&res, StatusCode::NOT_FOUND);
    }
}

/// An expense of `name`'s family imported from a ticket whose object was
/// never written (`stored_receipt`): its id and the URI of the ticket's
/// file.
async fn expense_of_a_ticket_without_its_object(
    router: &axum::Router,
    db: &PgPool,
    cookie: &str,
    group: &str,
    name: &str,
) -> (Uuid, String) {
    let (receipt, _) = stored_receipt(db, group, name, None).await;
    let res = import(
        router,
        cookie,
        group,
        receipt,
        json!({"to_budget": true,
               "lines": [{"name": "Pain", "quantity": 1.0, "price_cents": 189}]}),
    )
    .await;
    assert_status(&res, StatusCode::OK);
    let entry: Uuid = json_body(res).await["lines"][0]["budget_entry"]["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    (
        entry,
        format!("/groups/{group}/budget-entries/{entry}/receipt/content"),
    )
}

/// A ticket whose object is gone from the storage (#1069): its file
/// answers 410 `gone`, not the 500 of a storage that failed, so apps/web
/// can say which; the ticket itself is still served.
#[sqlx::test]
#[serial]
async fn the_file_of_a_ticket_gone_from_the_storage_is_gone(db: PgPool) {
    let test = "the_file_of_a_ticket_gone_from_the_storage_is_gone";
    let Some((router, _, _)) = router_on_minio(&db, test) else {
        return;
    };
    let (cookie, group) = family(&router, &db, "gone").await;
    let (entry, content) =
        expense_of_a_ticket_without_its_object(&router, &db, &cookie, &group, "gone").await;

    let res = call(&router, Method::GET, &content, Some(&cookie), None).await;
    assert_status(&res, StatusCode::GONE);
    assert_eq!(json_body(res).await, json!({"error": "gone"}));

    let res = call(
        &router,
        Method::GET,
        &format!("/groups/{group}/budget-entries/{entry}/receipt"),
        Some(&cookie),
        None,
    )
    .await;
    assert_status(&res, StatusCode::OK);
}

/// A storage that does not answer is no missing file: the ticket's file
/// stays a 500 (#1069).
#[sqlx::test]
#[serial]
async fn a_storage_not_answering_the_file_of_a_ticket_is_no_gone_file(db: PgPool) {
    // The tests' default storage answers nothing (`common::test_state`).
    let router = test_router(db.clone());
    let (cookie, group) = family(&router, &db, "file-down").await;
    let (_, content) =
        expense_of_a_ticket_without_its_object(&router, &db, &cookie, &group, "file-down").await;

    let res = call(&router, Method::GET, &content, Some(&cookie), None).await;
    assert_status(&res, StatusCode::INTERNAL_SERVER_ERROR);
}

/// The ticket goes with the last of its expenses (#1045), row and file;
/// before it, an expense deleted leaves it as it is. The stock written
/// from it stays.
#[sqlx::test]
#[serial]
async fn deleting_the_last_expense_of_a_ticket_deletes_its_file(db: PgPool) {
    let test = "deleting_the_last_expense_of_a_ticket_deletes_its_file";
    let Some((router, s3, bucket)) = router_on_minio(&db, test) else {
        return;
    };
    let storage = manage_our_home::storage::Storage::new(s3.clone(), bucket.clone());
    let (cookie, group) = family(&router, &db, "last").await;
    let (receipt, key, entries) = ticket_with_expenses(
        &router,
        &db,
        &storage,
        (&cookie, &group, "last"),
        two_lines(),
    )
    .await;

    let res = delete_entry(&router, &cookie, &group, entries[0]).await;
    assert_status(&res, StatusCode::NO_CONTENT);
    assert!(
        receipt_state(&db, receipt).await.is_some(),
        "one expense left"
    );
    assert!(object_exists(&s3, &bucket, &key).await, "one expense left");
    let res = call(
        &router,
        Method::GET,
        &format!("/groups/{group}/budget-entries/{}/receipt", entries[1]),
        Some(&cookie),
        None,
    )
    .await;
    assert_status(&res, StatusCode::OK);
    assert_eq!(json_body(res).await["entries"].as_array().unwrap().len(), 1);

    let res = delete_entry(&router, &cookie, &group, entries[1]).await;
    assert_status(&res, StatusCode::NO_CONTENT);
    assert_eq!(
        receipt_state(&db, receipt).await,
        None,
        "the row is deleted"
    );
    assert!(
        !object_exists(&s3, &bucket, &key).await,
        "the object is deleted"
    );
    assert_eq!(stock_and_budget_rows(&db).await, (2, 0));
}

/// The ticket's object is deleted before the expense's delete commits:
/// storage failing, the last expense stays, and its ticket.
#[sqlx::test]
#[serial]
async fn storage_failing_the_last_expense_of_a_ticket_stays(db: PgPool) {
    // The tests' default storage answers nothing (`common::test_state`).
    let router = test_router(db.clone());
    let (cookie, group) = family(&router, &db, "last-down").await;
    let (receipt, _) = stored_receipt(&db, &group, "last-down", None).await;
    let res = import(
        &router,
        &cookie,
        &group,
        receipt,
        json!({"to_budget": true,
               "lines": [{"name": "Pain", "quantity": 1.0, "price_cents": 189}]}),
    )
    .await;
    assert_status(&res, StatusCode::OK);
    let entry = json_body(res).await["lines"][0]["budget_entry"]["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();

    let res = delete_entry(&router, &cookie, &group, entry).await;
    assert_status(&res, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(stock_and_budget_rows(&db).await, (1, 1));
    assert!(receipt_state(&db, receipt).await.is_some());
}

/// The last two expenses of a ticket deleted at once: the ticket's row,
/// locked by both deletes, puts one after the other, and the second
/// deletes the ticket — never both leaving it behind.
#[sqlx::test]
#[serial]
async fn the_last_two_expenses_deleted_at_once_delete_the_ticket(db: PgPool) {
    let test = "the_last_two_expenses_deleted_at_once_delete_the_ticket";
    let Some((router, s3, bucket)) = router_on_minio(&db, test) else {
        return;
    };
    let storage = manage_our_home::storage::Storage::new(s3.clone(), bucket.clone());
    let (cookie, group) = family(&router, &db, "race").await;
    let (receipt, key, entries) = ticket_with_expenses(
        &router,
        &db,
        &storage,
        (&cookie, &group, "race"),
        two_lines(),
    )
    .await;

    // Both deletes held on the expenses' table: without the ticket's lock,
    // both would delete at once, each still seeing the other's expense.
    let mut hold = manage_our_home::db::begin(&db).await.unwrap();
    sqlx::query("LOCK TABLE budget_entries IN SHARE MODE")
        .execute(&mut *hold)
        .await
        .unwrap();
    let mut deletes = tokio::task::JoinSet::new();
    for entry in entries {
        let (router, cookie, group) = (router.clone(), cookie.clone(), group.clone());
        deletes.spawn(async move { delete_entry(&router, &cookie, &group, entry).await.status() });
    }
    assert_eq!(
        common::waiting_on_table(&db, 2, "budget_entries").await,
        1,
        "the second delete waits on the ticket's row, not on the table"
    );
    hold.rollback().await.unwrap();
    while let Some(status) = deletes.join_next().await {
        assert_eq!(status.unwrap(), StatusCode::NO_CONTENT);
    }
    assert_eq!(receipt_state(&db, receipt).await, None);
    assert!(!object_exists(&s3, &bucket, &key).await);
}
