//! `POST /groups/:id/stock-items/scan` and the barcode on a stock item
//! (#402), the GS1 2D codes it reads (#403) and the date a product's
//! category proposes (#404), end to end, with Open Food Facts played by a
//! local stub: no test here reaches the network.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::extract::Path;
use axum::http::{Method, StatusCode};
use axum::response::IntoResponse;
use common::{assert_status, call, json_body, set_cookie, test_state};
use sqlx::PgPool;

const NUTELLA: &str = "3017620422003";
/// Known to the stub under its EAN-13 form, `0036000291452`.
const UPC_A: &str = "036000291452";
const UNKNOWN: &str = "96385074";
const NAMELESS: &str = "4006381333931";
const FAILING: &str = "5000159484695";
const WEIGHED: &str = "2123456012347";
/// Known to the stub as a yogurt (`en:yogurts`, a 21-day shelf life).
const YOGURT: &str = "3033490001063";

/// Stands in for Open Food Facts: counts the reads it gets and answers as
/// the real service does — a product, a 404 carrying `status: 0`, a record
/// without a name, or a 500.
async fn off_stub() -> (String, Arc<AtomicUsize>) {
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = hits.clone();
    let app = axum::Router::new().route(
        "/api/v2/product/{code}",
        axum::routing::get(move |Path(code): Path<String>| {
            let counter = counter.clone();
            async move {
                counter.fetch_add(1, Ordering::SeqCst);
                let found = |product: serde_json::Value| {
                    axum::Json(serde_json::json!({ "code": code, "status": 1, "product": product }))
                        .into_response()
                };
                match code.as_str() {
                    NUTELLA => found(serde_json::json!({
                        "product_name": "Nutella",
                        "product_name_fr": "Pâte à tartiner Nutella",
                        "quantity": "400 g",
                        "categories_tags": ["en:spreads", "en:sweet-spreads"],
                    })),
                    "0036000291452" => found(serde_json::json!({ "product_name": "Mouchoirs" })),
                    YOGURT => found(serde_json::json!({
                        "product_name": "Yaourt nature",
                        "categories_tags": ["en:dairies", "en:fermented-milk-products", "en:yogurts"],
                    })),
                    NAMELESS => {
                        found(serde_json::json!({ "product_name": "", "quantity": "1 kg" }))
                    }
                    FAILING => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
                    _ => (
                        StatusCode::NOT_FOUND,
                        axum::Json(serde_json::json!({ "code": code, "status": 0 })),
                    )
                        .into_response(),
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, hits)
}

async fn router_with_off(db: PgPool) -> (axum::Router, Arc<AtomicUsize>) {
    let (base, hits) = off_stub().await;
    let mut state = test_state(db);
    state.openfoodfacts_base_url = base;
    (manage_our_home::build_router(state), hits)
}

async fn register_verify_login(router: &axum::Router, db: &PgPool, email: &str) -> String {
    let password = "scan-password1";
    call(
        router,
        Method::POST,
        "/auth/register",
        None,
        Some(serde_json::json!({"email": email, "password": password, "display_name": email, "declares_minimum_age": true, "accepts_terms": true})),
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
        Some(serde_json::json!({"email": email, "password": password})),
    )
    .await;
    set_cookie(&login).unwrap()
}

async fn create_group(router: &axum::Router, cookie: &str) -> String {
    let res = call(
        router,
        Method::POST,
        "/groups",
        Some(cookie),
        Some(serde_json::json!({"name": "Foyer"})),
    )
    .await;
    assert_status(&res, StatusCode::CREATED);
    json_body(res).await["id"].as_str().unwrap().to_string()
}

async fn scan(
    router: &axum::Router,
    cookie: &str,
    group_id: &str,
    raw: &str,
) -> axum::response::Response {
    call(
        router,
        Method::POST,
        &format!("/groups/{group_id}/stock-items/scan"),
        Some(cookie),
        Some(serde_json::json!({ "raw": raw })),
    )
    .await
}

async fn stock_count(db: &PgPool) -> i64 {
    sqlx::query_scalar::<_, i64>("SELECT count(*) FROM stock_items")
        .fetch_one(db)
        .await
        .unwrap()
}

#[sqlx::test]
async fn a_known_code_brings_the_product_and_writes_no_article(db: PgPool) {
    let (router, hits) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-known@example.test").await;
    let group_id = create_group(&router, &cookie).await;

    let res = scan(&router, &cookie, &group_id, NUTELLA).await;
    assert_status(&res, StatusCode::OK);
    let body = json_body(res).await;
    assert_eq!(body["code"], NUTELLA);
    assert_eq!(body["weighed"], false);
    assert_eq!(body["product"]["name"], "Pâte à tartiner Nutella");
    assert_eq!(body["product"]["quantity"], "400 g");
    assert_eq!(
        body["product"]["categories_tags"],
        serde_json::json!(["en:spreads", "en:sweet-spreads"])
    );
    assert!(body["existing_item_id"].is_null(), "{body}");
    // `en:spreads` has no shelf life: no date is proposed.
    assert!(body["expires_on"].is_null(), "{body}");
    assert!(body["expires_on_source"].is_null(), "{body}");
    assert!(body["expires_on_category"].is_null(), "{body}");
    assert_eq!(
        stock_count(&db).await,
        0,
        "a scan adds nothing to the stock"
    );
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    // The second scan is served from the cache.
    let again = json_body(scan(&router, &cookie, &group_id, NUTELLA).await).await;
    assert_eq!(again["product"]["name"], "Pâte à tartiner Nutella");
    assert_eq!(
        hits.load(Ordering::SeqCst),
        1,
        "Open Food Facts asked twice"
    );
}

#[sqlx::test]
async fn an_expired_cache_entry_is_asked_again(db: PgPool) {
    let (router, hits) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-expired@example.test").await;
    let group_id = create_group(&router, &cookie).await;
    sqlx::query(
        "INSERT INTO off_products (code, name, fetched_at) VALUES ($1, 'Ancien nom', now() - interval '31 days')",
    )
    .bind(NUTELLA)
    .execute(&db)
    .await
    .unwrap();

    let body = json_body(scan(&router, &cookie, &group_id, NUTELLA).await).await;
    assert_eq!(body["product"]["name"], "Pâte à tartiner Nutella");
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    let name: Option<String> = sqlx::query_scalar("SELECT name FROM off_products WHERE code = $1")
        .bind(NUTELLA)
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(name.as_deref(), Some("Pâte à tartiner Nutella"));
}

#[sqlx::test]
async fn an_expired_record_is_served_when_open_food_facts_fails(db: PgPool) {
    let (router, hits) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-stale@example.test").await;
    let group_id = create_group(&router, &cookie).await;
    sqlx::query(
        "INSERT INTO off_products (code, name, quantity, fetched_at) VALUES ($1, 'Ancienne fiche', '1 kg', now() - interval '31 days')",
    )
    .bind(FAILING)
    .execute(&db)
    .await
    .unwrap();

    let body = json_body(scan(&router, &cookie, &group_id, FAILING).await).await;
    assert_eq!(
        hits.load(Ordering::SeqCst),
        1,
        "the expired record is asked again"
    );
    assert_eq!(body["product"]["name"], "Ancienne fiche", "{body}");
    assert_eq!(body["product"]["quantity"], "1 kg", "{body}");
    // The failure is not written over the record.
    let fetched_recently: bool = sqlx::query_scalar(
        "SELECT fetched_at > now() - interval '1 day' FROM off_products WHERE code = $1",
    )
    .bind(FAILING)
    .fetch_one(&db)
    .await
    .unwrap();
    assert!(!fetched_recently);
}

#[sqlx::test]
async fn an_unknown_or_nameless_code_has_no_product_and_the_miss_is_cached(db: PgPool) {
    let (router, hits) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-unknown@example.test").await;
    let group_id = create_group(&router, &cookie).await;

    for code in [UNKNOWN, NAMELESS] {
        for _ in 0..2 {
            let res = scan(&router, &cookie, &group_id, code).await;
            assert_status(&res, StatusCode::OK);
            let body = json_body(res).await;
            assert_eq!(body["code"], code);
            assert!(body["product"].is_null(), "{code}: {body}");
        }
    }
    assert_eq!(hits.load(Ordering::SeqCst), 2, "one read per code");
}

#[sqlx::test]
async fn open_food_facts_failing_is_no_product_and_is_not_cached(db: PgPool) {
    let (router, hits) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-failing@example.test").await;
    let group_id = create_group(&router, &cookie).await;

    for _ in 0..2 {
        let res = scan(&router, &cookie, &group_id, FAILING).await;
        assert_status(&res, StatusCode::OK);
        assert!(json_body(res).await["product"].is_null());
    }
    assert_eq!(
        hits.load(Ordering::SeqCst),
        2,
        "a failure must not be cached"
    );
    let cached: i64 = sqlx::query_scalar("SELECT count(*) FROM off_products")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(cached, 0);
}

#[sqlx::test]
async fn open_food_facts_unreachable_is_no_product(db: PgPool) {
    // `test_state` points Open Food Facts at a port nothing listens on.
    let router = manage_our_home::build_router(test_state(db.clone()));
    let cookie = register_verify_login(&router, &db, "scan-down@example.test").await;
    let group_id = create_group(&router, &cookie).await;

    let res = scan(&router, &cookie, &group_id, NUTELLA).await;
    assert_status(&res, StatusCode::OK);
    let body = json_body(res).await;
    assert_eq!(body["code"], NUTELLA);
    assert!(body["product"].is_null(), "{body}");
}

#[sqlx::test]
async fn a_weighing_label_is_not_sent_to_open_food_facts(db: PgPool) {
    let (router, hits) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-weighed@example.test").await;
    let group_id = create_group(&router, &cookie).await;

    let res = scan(&router, &cookie, &group_id, WEIGHED).await;
    assert_status(&res, StatusCode::OK);
    let body = json_body(res).await;
    assert_eq!(body["weighed"], true);
    assert!(body["product"].is_null(), "{body}");
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}

#[sqlx::test]
async fn a_string_that_is_not_a_code_is_a_422(db: PgPool) {
    let (router, hits) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-invalid@example.test").await;
    let group_id = create_group(&router, &cookie).await;

    for raw in ["", "https://example.test", "3017620422004", "12345"] {
        let res = scan(&router, &cookie, &group_id, raw).await;
        assert_status(&res, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(json_body(res).await["error"], "invalid_barcode", "{raw:?}");
    }
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}

#[sqlx::test]
async fn a_non_member_cannot_scan_into_a_family(db: PgPool) {
    let (router, hits) = router_with_off(db.clone()).await;
    let owner = register_verify_login(&router, &db, "scan-owner@example.test").await;
    let outsider = register_verify_login(&router, &db, "scan-outsider@example.test").await;
    let group_id = create_group(&router, &owner).await;

    let res = scan(&router, &outsider, &group_id, NUTELLA).await;
    assert_status(&res, StatusCode::FORBIDDEN);
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}

#[sqlx::test]
async fn a_code_already_in_stock_names_the_article_for_any_member(db: PgPool) {
    let (router, hits) = router_with_off(db.clone()).await;
    let owner = register_verify_login(&router, &db, "scan-in-stock@example.test").await;
    let member = register_verify_login(&router, &db, "scan-member@example.test").await;
    let group_id = create_group(&router, &owner).await;
    let invite = call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/invitations"),
        Some(&owner),
        Some(serde_json::json!({})),
    )
    .await;
    let token = json_body(invite).await["token"]
        .as_str()
        .unwrap()
        .to_string();
    call(
        &router,
        Method::POST,
        &format!("/groups/invitations/{token}/accept"),
        Some(&member),
        None,
    )
    .await;

    // Created under its UPC-A form, stored under its EAN-13 one.
    let create = call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/stock-items"),
        Some(&owner),
        Some(serde_json::json!({"name": "Mouchoirs", "quantity": 1.0, "barcode": UPC_A})),
    )
    .await;
    assert_status(&create, StatusCode::CREATED);
    let item = json_body(create).await;
    assert_eq!(item["barcode"], "0036000291452");
    let item_id = item["id"].as_str().unwrap().to_string();

    // A standard member scans it under its EAN-13 form.
    let res = scan(&router, &member, &group_id, "0036000291452").await;
    assert_status(&res, StatusCode::OK);
    let body = json_body(res).await;
    assert_eq!(body["existing_item_id"], item_id.as_str());
    assert!(body["product"].is_null(), "{body}");
    assert_eq!(hits.load(Ordering::SeqCst), 0, "no product needed");

    // The rescan's increment is the quantity-only PATCH any member may send.
    let adjust = call(
        &router,
        Method::PATCH,
        &format!("/groups/{group_id}/stock-items/{item_id}"),
        Some(&member),
        Some(serde_json::json!({"quantity": 2.0})),
    )
    .await;
    assert_status(&adjust, StatusCode::OK);
    assert_eq!(json_body(adjust).await["barcode"], "0036000291452");

    // The same code in another family is not "already in stock" there.
    let other_group = create_group(&router, &member).await;
    let elsewhere = json_body(scan(&router, &member, &other_group, UPC_A).await).await;
    assert!(elsewhere["existing_item_id"].is_null(), "{elsewhere}");
    assert_eq!(elsewhere["product"]["name"], "Mouchoirs");
}

#[sqlx::test]
async fn a_second_article_with_the_same_code_is_a_409(db: PgPool) {
    let (router, _) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-dup@example.test").await;
    let group_id = create_group(&router, &cookie).await;
    let path = format!("/groups/{group_id}/stock-items");
    let create = |barcode: &'static str| {
        call(
            &router,
            Method::POST,
            &path,
            Some(&cookie),
            Some(serde_json::json!({"name": "Nutella", "quantity": 1.0, "barcode": barcode})),
        )
    };

    assert_status(&create(NUTELLA).await, StatusCode::CREATED);
    let dup = create(" 3 017620 422003 ").await;
    assert_status(&dup, StatusCode::CONFLICT);
    assert_eq!(json_body(dup).await["error"], "barcode_already_in_stock");
    assert_eq!(stock_count(&db).await, 1);

    // Articles without a code are not constrained.
    for _ in 0..2 {
        let res = call(
            &router,
            Method::POST,
            &format!("/groups/{group_id}/stock-items"),
            Some(&cookie),
            Some(serde_json::json!({"name": "Nutella", "quantity": 1.0})),
        )
        .await;
        assert_status(&res, StatusCode::CREATED);
        assert!(json_body(res).await["barcode"].is_null());
    }
}

#[sqlx::test]
async fn an_invalid_barcode_on_creation_is_a_400(db: PgPool) {
    let (router, _) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-badcode@example.test").await;
    let group_id = create_group(&router, &cookie).await;

    let res = call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/stock-items"),
        Some(&cookie),
        Some(serde_json::json!({"name": "Riz", "quantity": 1.0, "barcode": "3017620422004"})),
    )
    .await;
    assert_status(&res, StatusCode::BAD_REQUEST);
    assert_eq!(json_body(res).await["error"], "invalid_barcode");
    assert_eq!(stock_count(&db).await, 0);
}

/// (01) Nutella's GTIN-14, (10) a lot ended by the FNC1 separator (ASCII
/// 29), (17) its expiry date: what a GS1 DataMatrix decodes to (#403).
const GS1_NUTELLA: &str = "010301762042200310LOT-42\u{1d}17270131";

#[sqlx::test]
async fn a_gs1_element_string_brings_the_product_and_its_date(db: PgPool) {
    let (router, hits) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-gs1@example.test").await;
    let group_id = create_group(&router, &cookie).await;

    // The separator crosses the JSON body as `\u001d`.
    let body = serde_json::json!({ "raw": GS1_NUTELLA });
    assert!(body.to_string().contains(r"\u001d"), "{body}");
    let res = scan(&router, &cookie, &group_id, GS1_NUTELLA).await;
    assert_status(&res, StatusCode::OK);
    let body = json_body(res).await;
    // The GTIN-14 follows the EAN-13 path.
    assert_eq!(body["code"], NUTELLA);
    assert_eq!(body["product"]["name"], "Pâte à tartiner Nutella");
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    assert_eq!(body["expires_on"], "2027-01-31", "{body}");
    assert_eq!(body["expires_on_source"], "gs1", "{body}");
    assert_eq!(stock_count(&db).await, 0, "a scan adds nothing");

    // (15) alone is used; (17) wins over it.
    let best_before = json_body(
        scan(
            &router,
            &cookie,
            &group_id,
            "01030176204220031527011517270131",
        )
        .await,
    )
    .await;
    assert_eq!(best_before["expires_on"], "2027-01-31", "{best_before}");
    let only_15 =
        json_body(scan(&router, &cookie, &group_id, "010301762042200315270115").await).await;
    assert_eq!(only_15["expires_on"], "2027-01-15", "{only_15}");
}

#[sqlx::test]
async fn a_gs1_digital_link_brings_the_product_and_its_date(db: PgPool) {
    let (router, _) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-dl@example.test").await;
    let group_id = create_group(&router, &cookie).await;

    let res = scan(
        &router,
        &cookie,
        &group_id,
        "https://id.gs1.org/01/03017620422003/10/LOT42?17=270131",
    )
    .await;
    assert_status(&res, StatusCode::OK);
    let body = json_body(res).await;
    assert_eq!(body["code"], NUTELLA);
    assert_eq!(body["product"]["name"], "Pâte à tartiner Nutella");
    assert_eq!(body["expires_on"], "2027-01-31", "{body}");
    assert_eq!(body["expires_on_source"], "gs1", "{body}");

    // No date on the code: none in the answer, and no source.
    let undated = json_body(
        scan(
            &router,
            &cookie,
            &group_id,
            "https://id.gs1.org/01/03017620422003",
        )
        .await,
    )
    .await;
    assert_eq!(undated["code"], NUTELLA);
    assert!(undated["expires_on"].is_null(), "{undated}");
    assert!(undated["expires_on_source"].is_null(), "{undated}");
}

#[sqlx::test]
async fn a_gs1_code_already_in_stock_names_the_article_and_brings_the_date(db: PgPool) {
    let (router, hits) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-gs1-stock@example.test").await;
    let group_id = create_group(&router, &cookie).await;
    let create = call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/stock-items"),
        Some(&cookie),
        Some(serde_json::json!({"name": "Nutella", "quantity": 1.0, "barcode": NUTELLA, "expires_on": "2027-03-01"})),
    )
    .await;
    assert_status(&create, StatusCode::CREATED);
    let item_id = json_body(create).await["id"].as_str().unwrap().to_string();

    let body = json_body(scan(&router, &cookie, &group_id, GS1_NUTELLA).await).await;
    assert_eq!(body["existing_item_id"], item_id.as_str());
    assert_eq!(body["expires_on"], "2027-01-31", "{body}");
    assert_eq!(body["expires_on_source"], "gs1", "{body}");
    assert_eq!(hits.load(Ordering::SeqCst), 0, "no product needed");
    // Nothing is written to the article: the page proposes the date.
    let item = json_body(
        call(
            &router,
            Method::GET,
            &format!("/groups/{group_id}/stock-items/{item_id}"),
            Some(&cookie),
            None,
        )
        .await,
    )
    .await;
    assert_eq!(item["expires_on"], "2027-03-01");
}

#[sqlx::test]
async fn a_gs1_string_without_a_consumer_gtin_is_a_422(db: PgPool) {
    let (router, hits) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-gs1-bad@example.test").await;
    let group_id = create_group(&router, &cookie).await;

    for raw in [
        // A date but no (01).
        "17270131",
        // A case of the product (indicator digit 1).
        "011301762042200017270131",
        // A wrong check digit.
        "010301762042200417270131",
        "https://id.gs1.org/01/03017620422004?17=270131",
    ] {
        let res = scan(&router, &cookie, &group_id, raw).await;
        assert_status(&res, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(json_body(res).await["error"], "invalid_barcode", "{raw:?}");
    }
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}

#[sqlx::test]
async fn a_known_category_proposes_a_date_from_today_and_writes_nothing(db: PgPool) {
    let (router, _) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-category@example.test").await;
    let group_id = create_group(&router, &cookie).await;

    // Counted from the Paris day of the scan: either side of the call, in
    // case midnight passes during it.
    let before = manage_our_home_shared::validation::auth::paris_day(chrono::Utc::now());
    let res = scan(&router, &cookie, &group_id, YOGURT).await;
    let after = manage_our_home_shared::validation::auth::paris_day(chrono::Utc::now());
    assert_status(&res, StatusCode::OK);
    let body = json_body(res).await;
    assert_eq!(body["product"]["name"], "Yaourt nature");
    let expected: Vec<String> = [before, after]
        .iter()
        .map(|d| (*d + chrono::Days::new(21)).format("%Y-%m-%d").to_string())
        .collect();
    let got = body["expires_on"].as_str().unwrap_or_default().to_string();
    assert!(expected.contains(&got), "{body} vs {expected:?}");
    assert_eq!(body["expires_on_source"], "category", "{body}");
    assert_eq!(body["expires_on_category"], "Yaourts", "{body}");
    assert_eq!(stock_count(&db).await, 0, "a scan adds nothing");
}

#[sqlx::test]
async fn a_gs1_date_wins_over_the_category_and_its_absence_leaves_it(db: PgPool) {
    let (router, _) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-category-gs1@example.test").await;
    let group_id = create_group(&router, &cookie).await;

    // (01) YOGURT as a GTIN-14, (17) 2027-01-31.
    let dated =
        json_body(scan(&router, &cookie, &group_id, "010303349000106317270131").await).await;
    assert_eq!(dated["code"], YOGURT);
    assert_eq!(dated["expires_on"], "2027-01-31", "{dated}");
    assert_eq!(dated["expires_on_source"], "gs1", "{dated}");
    assert!(dated["expires_on_category"].is_null(), "{dated}");

    // The same product as a Digital Link without a date: the category.
    let undated = json_body(
        scan(
            &router,
            &cookie,
            &group_id,
            "https://id.gs1.org/01/03033490001063",
        )
        .await,
    )
    .await;
    assert_eq!(undated["expires_on_source"], "category", "{undated}");
    assert_eq!(undated["expires_on_category"], "Yaourts", "{undated}");
}

#[sqlx::test]
async fn an_article_already_in_stock_gets_no_category_date(db: PgPool) {
    let (router, _) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-category-stock@example.test").await;
    let group_id = create_group(&router, &cookie).await;
    let create = call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/stock-items"),
        Some(&cookie),
        Some(serde_json::json!({"name": "Yaourts", "quantity": 4.0, "barcode": YOGURT})),
    )
    .await;
    assert_status(&create, StatusCode::CREATED);

    // The article has its own date, or none on purpose: the category
    // would only guess, and the scan does not ask for the product.
    let body = json_body(scan(&router, &cookie, &group_id, YOGURT).await).await;
    assert!(body["existing_item_id"].is_string(), "{body}");
    assert!(body["expires_on"].is_null(), "{body}");
    assert!(body["expires_on_source"].is_null(), "{body}");
}

/// Issue #1134: a product whose name the family linked to « Non
/// alimentaire » gets no date from its category; the date its GS1 code
/// carries, its own, still comes back. Deleting the link restores the
/// category's.
#[sqlx::test]
async fn a_non_food_product_gets_no_category_date(db: PgPool) {
    let (router, _) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-non-food@example.test").await;
    let group_id = create_group(&router, &cookie).await;
    let link = format!("/groups/{group_id}/ingredient-links/Yaourt%20nature");
    let res = call(
        &router,
        Method::PUT,
        &link,
        Some(&cookie),
        Some(serde_json::json!({"tag": "non-food"})),
    )
    .await;
    assert_status(&res, StatusCode::OK);

    let body = json_body(scan(&router, &cookie, &group_id, YOGURT).await).await;
    assert_eq!(body["product"]["name"], "Yaourt nature", "{body}");
    assert!(body["expires_on"].is_null(), "{body}");
    assert!(body["expires_on_source"].is_null(), "{body}");
    assert!(body["expires_on_category"].is_null(), "{body}");

    // (01) YOGURT as a GTIN-14, (17) 2027-01-31.
    let dated =
        json_body(scan(&router, &cookie, &group_id, "010303349000106317270131").await).await;
    assert_eq!(dated["expires_on"], "2027-01-31", "{dated}");
    assert_eq!(dated["expires_on_source"], "gs1", "{dated}");

    // Another family, without the link, gets the category's date.
    let other = create_group(&router, &cookie).await;
    let elsewhere = json_body(scan(&router, &cookie, &other, YOGURT).await).await;
    assert_eq!(elsewhere["expires_on_category"], "Yaourts", "{elsewhere}");

    let res = call(&router, Method::DELETE, &link, Some(&cookie), None).await;
    assert_status(&res, StatusCode::NO_CONTENT);
    let body = json_body(scan(&router, &cookie, &group_id, YOGURT).await).await;
    assert_eq!(body["expires_on_source"], "category", "{body}");
    assert_eq!(body["expires_on_category"], "Yaourts", "{body}");
}

/// Issue #1135: a known product comes with the type the form proposes —
/// its most specific category the taxonomy knows, or the family's link for
/// its name, which comes first; a product whose categories the taxonomy
/// does not know names the last one; no product, no type.
#[sqlx::test]
async fn a_known_product_comes_with_the_type_to_propose(db: PgPool) {
    let (router, _) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-type@example.test").await;
    let group_id = create_group(&router, &cookie).await;

    let body = json_body(scan(&router, &cookie, &group_id, YOGURT).await).await;
    assert_eq!(body["item_type"]["tag"], "en:yogurts", "{body}");
    assert_eq!(body["item_type"]["label"], "Yaourts", "{body}");
    assert_eq!(body["item_type"]["from_link"], false, "{body}");
    assert!(body["unmatched_category"].is_null(), "{body}");

    let link = format!("/groups/{group_id}/ingredient-links/Yaourt%20nature");
    let res = call(
        &router,
        Method::PUT,
        &link,
        Some(&cookie),
        Some(serde_json::json!({"tag": "non-food"})),
    )
    .await;
    assert_status(&res, StatusCode::OK);
    let body = json_body(scan(&router, &cookie, &group_id, YOGURT).await).await;
    assert_eq!(body["item_type"]["tag"], "non-food", "{body}");
    assert_eq!(body["item_type"]["label"], "Non alimentaire", "{body}");
    assert_eq!(body["item_type"]["from_link"], true, "{body}");

    // « Mouchoirs » has no category at all, and its name none either:
    // « Non alimentaire », to be confirmed (#1138); no category named.
    let body = json_body(scan(&router, &cookie, &group_id, "0036000291452").await).await;
    assert_eq!(
        body["item_type"],
        serde_json::json!({"tag": "non-food", "label": "Non alimentaire", "from_link": false, "guess": "non_food"}),
        "{body}"
    );
    assert!(body["unmatched_category"].is_null(), "{body}");
    // An unknown code has no product, hence no type.
    let body = json_body(scan(&router, &cookie, &group_id, UNKNOWN).await).await;
    assert!(body["product"].is_null(), "{body}");
    assert!(body["item_type"].is_null(), "{body}");
}

#[sqlx::test]
async fn a_code_already_in_stock_brings_its_cached_pack_size(db: PgPool) {
    let (router, hits) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-pack-size@example.test").await;
    let group_id = create_group(&router, &cookie).await;

    // Never scanned: the code is in stock, the cache knows nothing of it.
    let create = call(
        &router,
        Method::POST,
        &format!("/groups/{group_id}/stock-items"),
        Some(&cookie),
        Some(serde_json::json!({"name": "Nutella", "quantity": 400.0, "unit": "g", "barcode": NUTELLA})),
    )
    .await;
    assert_status(&create, StatusCode::CREATED);
    let body = json_body(scan(&router, &cookie, &group_id, NUTELLA).await).await;
    assert!(body["existing_item_id"].is_string(), "{body}");
    assert!(body["existing_pack_size"].is_null(), "{body}");
    assert_eq!(hits.load(Ordering::SeqCst), 0, "no product asked for");

    // Once another family's scan has cached the record, the size comes
    // with the article already in stock — still without asking.
    let other_group = create_group(&router, &cookie).await;
    let elsewhere = json_body(scan(&router, &cookie, &other_group, NUTELLA).await).await;
    assert_eq!(elsewhere["product"]["quantity"], "400 g", "{elsewhere}");
    assert!(elsewhere["existing_pack_size"].is_null(), "{elsewhere}");
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    let body = json_body(scan(&router, &cookie, &group_id, NUTELLA).await).await;
    assert_eq!(body["existing_pack_size"], "400 g", "{body}");
    assert!(body["product"].is_null(), "{body}");
    assert_eq!(hits.load(Ordering::SeqCst), 1, "the cache answered");
}

/// A valid EAN-13 the stub does not know, one per `i`: `400` and `i` on
/// nine digits, then the check digit.
fn unknown_ean13(i: usize) -> String {
    let body = format!("400{i:09}");
    let sum: u32 = body
        .chars()
        .enumerate()
        .map(|(k, c)| c.to_digit(10).unwrap() * if k % 2 == 0 { 1 } else { 3 })
        .sum();
    format!("{body}{}", (10 - sum % 10) % 10)
}

/// #428: two instances of the API on one database — two replicas — send
/// Open Food Facts the reads of one: `RATE_LIMIT` a minute in all, not per
/// instance. Each scan asks a code no one asked before, so the cache
/// spares nothing.
#[sqlx::test]
async fn two_instances_send_open_food_facts_the_reads_of_one(db: PgPool) {
    use manage_our_home::stocks::openfoodfacts::RATE_LIMIT;

    let (base, hits) = off_stub().await;
    let instance = || {
        let mut state = test_state(db.clone());
        state.openfoodfacts_base_url = base.clone();
        manage_our_home::build_router(state)
    };
    let (a, b) = (instance(), instance());
    let cookie = register_verify_login(&a, &db, "scan-replicas@example.test").await;
    let group_id = create_group(&a, &cookie).await;

    for i in 0..RATE_LIMIT + 5 {
        let router = if i % 2 == 0 { &a } else { &b };
        let res = scan(router, &cookie, &group_id, &unknown_ean13(i)).await;
        assert_status(&res, StatusCode::OK);
    }
    assert_eq!(hits.load(Ordering::SeqCst), RATE_LIMIT);
    // Past the limit, no miss was cached: the code is asked again later.
    let cached: i64 = sqlx::query_scalar("SELECT count(*) FROM off_products")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(cached, RATE_LIMIT as i64);
    // One row for the whole server, holding the admitted reads only.
    let rows: Vec<(String, i32)> = sqlx::query_as(
        "SELECT kind, cardinality(admitted) FROM rate_limit_log WHERE kind = 'openfoodfacts'",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(rows, vec![("openfoodfacts".to_string(), RATE_LIMIT as i32)]);
}

/// The same, with every scan sent at once, half to each instance: the
/// lock makes them wait on each other, so a burst does not slip past the
/// limit either.
#[sqlx::test]
async fn a_burst_across_two_instances_sends_open_food_facts_the_reads_of_one(db: PgPool) {
    use manage_our_home::stocks::openfoodfacts::RATE_LIMIT;

    let (base, hits) = off_stub().await;
    let instance = || {
        let mut state = test_state(db.clone());
        state.openfoodfacts_base_url = base.clone();
        manage_our_home::build_router(state)
    };
    let (a, b) = (instance(), instance());
    let cookie = register_verify_login(&a, &db, "scan-burst@example.test").await;
    let group_id = create_group(&a, &cookie).await;

    let scans = (0..2 * RATE_LIMIT).map(|i| {
        let router = if i % 2 == 0 { a.clone() } else { b.clone() };
        let (cookie, group_id) = (cookie.clone(), group_id.clone());
        async move {
            let res = scan(&router, &cookie, &group_id, &unknown_ean13(i)).await;
            assert_status(&res, StatusCode::OK);
        }
    });
    futures::future::join_all(scans).await;
    assert_eq!(hits.load(Ordering::SeqCst), RATE_LIMIT);
}

/// #428: a read the limit cannot count is not sent. With its table out of
/// reach, the scan answers without a product, Open Food Facts is not
/// asked, and nothing is cached.
#[sqlx::test]
async fn a_read_the_limit_cannot_count_is_not_sent(db: PgPool) {
    let (router, hits) = router_with_off(db.clone()).await;
    let cookie = register_verify_login(&router, &db, "scan-nolimit@example.test").await;
    let group_id = create_group(&router, &cookie).await;
    sqlx::query("ALTER TABLE rate_limit_log RENAME TO rate_limit_log_gone")
        .execute(&db)
        .await
        .unwrap();

    let res = scan(&router, &cookie, &group_id, NUTELLA).await;
    assert_status(&res, StatusCode::OK);
    let body = json_body(res).await;
    assert!(body["product"].is_null(), "{body}");
    assert_eq!(hits.load(Ordering::SeqCst), 0, "Open Food Facts asked");
    let cached: i64 = sqlx::query_scalar("SELECT count(*) FROM off_products")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(cached, 0);
}
