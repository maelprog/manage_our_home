//! `POST /groups/{id}/receipts` (#1040): a till receipt uploaded, read and
//! proposed as stock lines.
//!
//! The readings need the readers of the API's image (Tesseract, poppler)
//! and a real MinIO for the object; a test that needs either and finds it
//! missing prints `skipping <its name>`, which fails ci.yml's `test` job.
//! Every upload runs alone in the process (`serial`): while a reading goes,
//! any other upload is answered 503, which is what one test checks.

mod common;

use std::sync::{Arc, Mutex};

use axum::http::{header, Method, StatusCode};
use common::{
    assert_status, call, call_upload, json_body, real_minio_from_env, set_cookie, test_router,
    test_router_with_storage,
};
use manage_our_home::receipts::ocr::{self, MAX_FILE_BYTES};
use manage_our_home_shared::dto::receipts::ReceiptAnalysis;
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
        ("receipt-encrypted.pdf", StatusCode::UNPROCESSABLE_ENTITY),
    ] {
        let res = upload(&router, &cookie, &group, name, &fixture(name)).await;
        assert_status(&res, expected);
        answers.push(serde_json::to_string(&json_body(res).await).unwrap());
    }
    // The two readings are stored; the refused one (422) left no row.
    assert_eq!(receipts_rows(&db).await, 2);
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
        "SUPERMARCHE",
        "TOTAL",
        "IHDR",
        "%PDF",
        "Courier",
    ] {
        assert!(!logs.contains(word), "{word:?} in the logs");
    }
    // The answer gives the articles' labels and the store, never the
    // ticket's other lines: its total line is not one of them.
    for answer in &answers {
        assert!(!answer.contains("TOTAL"), "{answer}");
    }
}
