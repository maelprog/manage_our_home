//! Receiving the groceries into the stock (#471): `GET`/`POST
//! /groups/:id/stock-items/reception`.

mod common;

use axum::http::{Method, StatusCode};
use common::{assert_status, call, json_body, set_cookie, test_router};
use serde_json::{json, Value};
use sqlx::PgPool;

async fn register_verify_login(
    router: &axum::Router,
    db: &PgPool,
    email: &str,
    password: &str,
) -> String {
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

async fn create_group(router: &axum::Router, cookie: &str, name: &str) -> String {
    let res = call(
        router,
        Method::POST,
        "/groups",
        Some(cookie),
        Some(json!({"name": name})),
    )
    .await;
    assert_status(&res, StatusCode::CREATED);
    json_body(res).await["id"].as_str().unwrap().to_string()
}

async fn join(router: &axum::Router, owner: &str, member: &str, group_id: &str) {
    let invite = call(
        router,
        Method::POST,
        &format!("/groups/{group_id}/invitations"),
        Some(owner),
        Some(json!({})),
    )
    .await;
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
    assert!(accept.status().is_success(), "{}", accept.status());
}

async fn stock(router: &axum::Router, cookie: &str, group_id: &str, body: Value) -> String {
    let res = call(
        router,
        Method::POST,
        &format!("/groups/{group_id}/stock-items"),
        Some(cookie),
        Some(body),
    )
    .await;
    assert_status(&res, StatusCode::CREATED);
    json_body(res).await["id"].as_str().unwrap().to_string()
}

/// A grocery item, checked off.
async fn checked(router: &axum::Router, cookie: &str, group_id: &str, body: Value) -> String {
    let res = call(
        router,
        Method::POST,
        &format!("/groups/{group_id}/grocery-items"),
        Some(cookie),
        Some(body),
    )
    .await;
    assert_status(&res, StatusCode::CREATED);
    let id = json_body(res).await["id"].as_str().unwrap().to_string();
    let check = call(
        router,
        Method::POST,
        &format!("/groups/{group_id}/grocery-items/{id}/check"),
        Some(cookie),
        Some(json!({"checked": true})),
    )
    .await;
    assert_status(&check, StatusCode::OK);
    id
}

async fn receive(
    router: &axum::Router,
    cookie: &str,
    group_id: &str,
    items: Value,
) -> axum::http::Response<axum::body::Body> {
    call(
        router,
        Method::POST,
        &format!("/groups/{group_id}/stock-items/reception"),
        Some(cookie),
        Some(json!({ "items": items })),
    )
    .await
}

async fn proposals(router: &axum::Router, cookie: &str, group_id: &str) -> Vec<Value> {
    let res = call(
        router,
        Method::GET,
        &format!("/groups/{group_id}/stock-items/reception"),
        Some(cookie),
        None,
    )
    .await;
    assert_status(&res, StatusCode::OK);
    json_body(res).await["items"].as_array().unwrap().clone()
}

async fn stock_items(router: &axum::Router, cookie: &str, group_id: &str) -> Vec<Value> {
    let res = call(
        router,
        Method::GET,
        &format!("/groups/{group_id}/stock-items"),
        Some(cookie),
        None,
    )
    .await;
    assert_status(&res, StatusCode::OK);
    json_body(res).await["items"].as_array().unwrap().clone()
}

async fn grocery_ids(router: &axum::Router, cookie: &str, group_id: &str) -> Vec<String> {
    let res = call(
        router,
        Method::GET,
        &format!("/groups/{group_id}/grocery-items"),
        Some(cookie),
        None,
    )
    .await;
    assert_status(&res, StatusCode::OK);
    json_body(res).await["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap().to_string())
        .collect()
}

async fn error_code(res: axum::http::Response<axum::body::Body>) -> String {
    json_body(res).await["error"].as_str().unwrap().to_string()
}

/// AC: « lait 2 L » received against an undated « Lait 1 L » merges → 3 L,
/// and the item leaves the list.
#[sqlx::test]
async fn an_undated_receipt_merges_into_the_matching_line(db: PgPool) {
    let router = test_router(db.clone());
    let cookie =
        register_verify_login(&router, &db, "rcv-merge@example.test", "owner-password1").await;
    let group_id = create_group(&router, &cookie, "Foyer").await;
    let milk = stock(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Lait", "quantity": 1.0, "unit": "L"}),
    )
    .await;
    let item = checked(
        &router,
        &cookie,
        &group_id,
        json!({"name": "lait", "quantity": 2.0, "unit": "L"}),
    )
    .await;
    // An unchecked item is not proposed.
    let pending = {
        let res = call(
            &router,
            Method::POST,
            &format!("/groups/{group_id}/grocery-items"),
            Some(&cookie),
            Some(json!({"name": "Pain"})),
        )
        .await;
        json_body(res).await["id"].as_str().unwrap().to_string()
    };

    let proposed = proposals(&router, &cookie, &group_id).await;
    assert_eq!(proposed.len(), 1, "{proposed:?}");
    assert_eq!(proposed[0]["grocery_item_id"], item.as_str());
    assert_eq!(proposed[0]["mode"], "merge");
    assert_eq!(proposed[0]["quantity"], 2.0);
    assert_eq!(proposed[0]["unit"], "L");
    assert_eq!(proposed[0]["stock_item"]["id"], milk.as_str());

    let res = receive(
        &router,
        &cookie,
        &group_id,
        json!([{"grocery_item_id": item}]),
    )
    .await;
    assert_status(&res, StatusCode::OK);
    let lines = json_body(res).await["items"].as_array().unwrap().clone();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["mode"], "merge");
    assert_eq!(lines[0]["stock_item"]["id"], milk.as_str());
    assert_eq!(lines[0]["stock_item"]["quantity"], 3.0);

    let stock = stock_items(&router, &cookie, &group_id).await;
    assert_eq!(stock.len(), 1, "no new line: {stock:?}");
    assert_eq!(stock[0]["quantity"], 3.0);
    assert_eq!(
        grocery_ids(&router, &cookie, &group_id).await,
        vec![pending]
    );
}

/// AC: a date different from the line's proposes `new`; the receipt makes a
/// line of its own and leaves the existing one as it was. Forcing `merge`
/// there is refused.
#[sqlx::test]
async fn a_different_date_makes_a_new_line(db: PgPool) {
    let router = test_router(db.clone());
    let cookie =
        register_verify_login(&router, &db, "rcv-new@example.test", "owner-password1").await;
    let group_id = create_group(&router, &cookie, "Foyer").await;
    let milk = stock(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Lait", "quantity": 1.0, "unit": "L", "expires_on": "2026-11-01"}),
    )
    .await;
    let item = checked(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Lait", "quantity": 2.0, "unit": "L"}),
    )
    .await;

    let forced = receive(
        &router,
        &cookie,
        &group_id,
        json!([{"grocery_item_id": item, "expires_on": "2026-11-05", "mode": "merge"}]),
    )
    .await;
    assert_status(&forced, StatusCode::CONFLICT);
    assert_eq!(error_code(forced).await, "no_stock_to_merge");
    assert_eq!(
        grocery_ids(&router, &cookie, &group_id).await,
        vec![item.clone()]
    );

    let res = receive(
        &router,
        &cookie,
        &group_id,
        json!([{"grocery_item_id": item, "expires_on": "2026-11-05"}]),
    )
    .await;
    assert_status(&res, StatusCode::OK);
    let line = json_body(res).await["items"][0].clone();
    assert_eq!(line["mode"], "new");
    assert_ne!(line["stock_item"]["id"], milk.as_str());
    assert_eq!(line["stock_item"]["expires_on"], "2026-11-05");
    assert_eq!(line["stock_item"]["quantity"], 2.0);

    let stock = stock_items(&router, &cookie, &group_id).await;
    assert_eq!(stock.len(), 2, "{stock:?}");
    let old = stock.iter().find(|s| s["id"] == milk.as_str()).unwrap();
    assert_eq!(old["quantity"], 1.0);
    assert_eq!(old["expires_on"], "2026-11-01");
    assert!(grocery_ids(&router, &cookie, &group_id).await.is_empty());
}

/// `new` chosen against a matching line, edited fields, and two items of the
/// same article in one lot: the second merges into the line the first made.
#[sqlx::test]
async fn the_mode_and_fields_sent_are_applied(db: PgPool) {
    let router = test_router(db.clone());
    let cookie =
        register_verify_login(&router, &db, "rcv-fields@example.test", "owner-password1").await;
    let group_id = create_group(&router, &cookie, "Foyer").await;
    let rice = stock(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Riz", "quantity": 1.0, "unit": "kg"}),
    )
    .await;
    let rice_item = checked(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Riz", "quantity": 1.0, "unit": "kg"}),
    )
    .await;
    let yogurt_a = checked(&router, &cookie, &group_id, json!({"name": "Yaourts"})).await;
    let yogurt_b = checked(
        &router,
        &cookie,
        &group_id,
        json!({"name": "yaourts nature"}),
    )
    .await;

    let res = receive(
        &router,
        &cookie,
        &group_id,
        json!([
            {"grocery_item_id": rice_item, "mode": "new"},
            {"grocery_item_id": yogurt_a, "quantity": 4.0, "unit": "pot"},
            {"grocery_item_id": yogurt_b, "name": "Yaourts", "quantity": 8.0, "unit": "pot"},
        ]),
    )
    .await;
    assert_status(&res, StatusCode::OK);
    let lines = json_body(res).await["items"].as_array().unwrap().clone();
    assert_eq!(lines[0]["mode"], "new");
    assert_ne!(lines[0]["stock_item"]["id"], rice.as_str());
    assert_eq!(lines[1]["mode"], "new");
    assert_eq!(lines[2]["mode"], "merge");
    assert_eq!(lines[2]["stock_item"]["id"], lines[1]["stock_item"]["id"]);
    assert_eq!(lines[2]["stock_item"]["quantity"], 12.0);

    let stock = stock_items(&router, &cookie, &group_id).await;
    assert_eq!(
        stock.len(),
        3,
        "two rice lines and one yogurt line: {stock:?}"
    );
    assert!(grocery_ids(&router, &cookie, &group_id).await.is_empty());
}

/// AC (atomicity, isolation): an item of another group in the lot refuses
/// the whole lot; so does an invalid item after a valid one. Nothing is
/// applied either way.
#[sqlx::test]
async fn a_bad_item_refuses_the_whole_lot(db: PgPool) {
    let router = test_router(db.clone());
    let cookie =
        register_verify_login(&router, &db, "rcv-atomic@example.test", "owner-password1").await;
    let home = create_group(&router, &cookie, "Foyer").await;
    let other = create_group(&router, &cookie, "Chalet").await;
    stock(
        &router,
        &cookie,
        &home,
        json!({"name": "Lait", "quantity": 1.0, "unit": "L"}),
    )
    .await;
    let milk_item = checked(
        &router,
        &cookie,
        &home,
        json!({"name": "Lait", "quantity": 2.0, "unit": "L"}),
    )
    .await;
    let foreign = checked(
        &router,
        &cookie,
        &other,
        json!({"name": "Bois", "quantity": 3.0}),
    )
    .await;

    let res = receive(
        &router,
        &cookie,
        &home,
        json!([{"grocery_item_id": milk_item}, {"grocery_item_id": foreign}]),
    )
    .await;
    assert_status(&res, StatusCode::NOT_FOUND);

    let res = receive(
        &router,
        &cookie,
        &home,
        json!([{"grocery_item_id": milk_item}, {"grocery_item_id": milk_item}]),
    )
    .await;
    assert_status(&res, StatusCode::BAD_REQUEST);
    assert_eq!(error_code(res).await, "duplicate_grocery_item");

    let bread = checked(&router, &cookie, &home, json!({"name": "Pain"})).await;
    let res = receive(
        &router,
        &cookie,
        &home,
        json!([{"grocery_item_id": milk_item}, {"grocery_item_id": bread, "quantity": 0.0}]),
    )
    .await;
    assert_status(&res, StatusCode::BAD_REQUEST);
    assert_eq!(error_code(res).await, "quantity_must_be_positive");

    let empty = receive(&router, &cookie, &home, json!([])).await;
    assert_status(&empty, StatusCode::BAD_REQUEST);
    assert_eq!(error_code(empty).await, "items_required");

    let stock = stock_items(&router, &cookie, &home).await;
    assert_eq!(stock.len(), 1);
    assert_eq!(stock[0]["quantity"], 1.0, "the merge was rolled back");
    let mut left = grocery_ids(&router, &cookie, &home).await;
    left.sort();
    let mut expected = vec![milk_item, bread];
    expected.sort();
    assert_eq!(left, expected);
    assert_eq!(grocery_ids(&router, &cookie, &other).await, vec![foreign]);
    assert!(stock_items(&router, &cookie, &other).await.is_empty());
}

/// Permissions are those of stock creation: any member receives, whoever
/// added the item; an outsider is refused.
#[sqlx::test]
async fn any_member_receives_and_an_outsider_is_refused(db: PgPool) {
    let router = test_router(db.clone());
    let owner =
        register_verify_login(&router, &db, "rcv-owner@example.test", "owner-password1").await;
    let member =
        register_verify_login(&router, &db, "rcv-member@example.test", "member-password1").await;
    let outsider = register_verify_login(
        &router,
        &db,
        "rcv-outsider@example.test",
        "outsider-password1",
    )
    .await;
    let group_id = create_group(&router, &owner, "Foyer").await;
    join(&router, &owner, &member, &group_id).await;
    let item = checked(
        &router,
        &owner,
        &group_id,
        json!({"name": "Farine", "quantity": 1.0, "unit": "kg"}),
    )
    .await;

    let get = call(
        &router,
        Method::GET,
        &format!("/groups/{group_id}/stock-items/reception"),
        Some(&outsider),
        None,
    )
    .await;
    assert_status(&get, StatusCode::FORBIDDEN);
    let post = receive(
        &router,
        &outsider,
        &group_id,
        json!([{"grocery_item_id": item}]),
    )
    .await;
    assert_status(&post, StatusCode::FORBIDDEN);

    let res = receive(
        &router,
        &member,
        &group_id,
        json!([{"grocery_item_id": item}]),
    )
    .await;
    assert_status(&res, StatusCode::OK);
    assert!(grocery_ids(&router, &owner, &group_id).await.is_empty());
    assert_eq!(stock_items(&router, &owner, &group_id).await.len(), 1);
}

/// Two receptions of the same lot at once: the second waits on the first's
/// lock on the grocery items, then finds them gone. The stock is incremented
/// once.
#[sqlx::test]
async fn a_lot_received_twice_at_once_is_received_once(db: PgPool) {
    let router = test_router(db.clone());
    let cookie =
        register_verify_login(&router, &db, "rcv-race@example.test", "owner-password1").await;
    let group_id = create_group(&router, &cookie, "Foyer").await;
    let milk = stock(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Lait", "quantity": 1.0, "unit": "L"}),
    )
    .await;
    let item = checked(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Lait", "quantity": 2.0, "unit": "L"}),
    )
    .await;

    // Hold the stock line, so that both receptions are parked on a lock
    // before either can commit.
    let mut hold = manage_our_home::db::begin(&db).await.unwrap();
    sqlx::query("SELECT 1 FROM stock_items WHERE id = $1 FOR UPDATE")
        .bind(milk.parse::<uuid::Uuid>().unwrap())
        .execute(&mut *hold)
        .await
        .unwrap();

    let spawn = || {
        let (router, cookie, group_id) = (router.clone(), cookie.clone(), group_id.clone());
        let lot = json!([{"grocery_item_id": item}]);
        tokio::spawn(async move { receive(&router, &cookie, &group_id, lot).await.status() })
    };
    let (a, b) = (spawn(), spawn());
    common::wait_for_lock_waiters(&db, None, 2).await;
    hold.commit().await.unwrap();

    let mut statuses = vec![a.await.unwrap(), b.await.unwrap()];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::NOT_FOUND]);
    let stock = stock_items(&router, &cookie, &group_id).await;
    assert_eq!(stock.len(), 1);
    assert_eq!(stock[0]["quantity"], 3.0, "incremented once");
}

/// Arbitration of 2026-10-25: `GET` plans the lot like `POST`. Two checked
/// « lait » without stock are proposed `new` then `merge`, and sending the
/// proposal back applies exactly that.
#[sqlx::test]
async fn the_get_proposes_what_the_post_applies(db: PgPool) {
    let router = test_router(db.clone());
    let cookie =
        register_verify_login(&router, &db, "rcv-plan@example.test", "owner-password1").await;
    let group_id = create_group(&router, &cookie, "Foyer").await;
    checked(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Lait", "quantity": 1.0, "unit": "L"}),
    )
    .await;
    checked(
        &router,
        &cookie,
        &group_id,
        json!({"name": "lait", "quantity": 2.0, "unit": "L"}),
    )
    .await;

    let proposed = proposals(&router, &cookie, &group_id).await;
    let modes: Vec<&str> = proposed
        .iter()
        .map(|p| p["mode"].as_str().unwrap())
        .collect();
    assert_eq!(modes, ["new", "merge"]);
    assert!(
        proposed.iter().all(|p| p["stock_item"].is_null()),
        "{proposed:?}"
    );

    let lot: Vec<Value> = proposed
        .iter()
        .map(|p| json!({"grocery_item_id": p["grocery_item_id"]}))
        .collect();
    let res = receive(&router, &cookie, &group_id, Value::Array(lot)).await;
    assert_status(&res, StatusCode::OK);
    let applied = json_body(res).await["items"].as_array().unwrap().clone();
    let applied_modes: Vec<&str> = applied
        .iter()
        .map(|p| p["mode"].as_str().unwrap())
        .collect();
    assert_eq!(applied_modes, modes);
    assert_eq!(
        applied[1]["stock_item"]["id"],
        applied[0]["stock_item"]["id"]
    );

    let stock = stock_items(&router, &cookie, &group_id).await;
    assert_eq!(stock.len(), 1, "{stock:?}");
    assert_eq!(stock[0]["quantity"], 3.0);
}

/// A received quantity, or the sum of a merge, above the bound is a 400, not
/// a `float8` overflow; nothing is applied.
#[sqlx::test]
async fn a_quantity_out_of_bounds_is_refused(db: PgPool) {
    let router = test_router(db.clone());
    let cookie =
        register_verify_login(&router, &db, "rcv-bound@example.test", "owner-password1").await;
    let group_id = create_group(&router, &cookie, "Foyer").await;
    let salt_line = stock(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Sel", "quantity": 1.0, "unit": "kg"}),
    )
    .await;
    // A line above the bound can no longer be created (#649); one written
    // before the bound still exists, so the merge guard is kept against it.
    sqlx::query("UPDATE stock_items SET quantity = 1e308 WHERE id = $1::uuid")
        .bind(&salt_line)
        .execute(&db)
        .await
        .unwrap();
    stock(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Riz", "quantity": 9e8, "unit": "kg"}),
    )
    .await;
    let salt = checked(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Sel", "quantity": 1e308, "unit": "kg"}),
    )
    .await;
    let rice = checked(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Riz", "quantity": 1.0, "unit": "kg"}),
    )
    .await;

    for lot in [
        json!([{"grocery_item_id": salt}]),
        json!([{"grocery_item_id": salt, "quantity": 1.0}]),
        json!([{"grocery_item_id": rice, "quantity": 2e8}]),
        json!([{"grocery_item_id": rice, "quantity": 2e9, "mode": "new"}]),
    ] {
        let res = receive(&router, &cookie, &group_id, lot.clone()).await;
        assert_status(&res, StatusCode::BAD_REQUEST);
        assert_eq!(error_code(res).await, "quantity_too_large", "{lot}");
    }

    let stock = stock_items(&router, &cookie, &group_id).await;
    let rice_line = stock.iter().find(|s| s["name"] == "Riz").unwrap();
    assert_eq!(rice_line["quantity"], 9e8);
    assert_eq!(stock.len(), 2);
    assert_eq!(grocery_ids(&router, &cookie, &group_id).await.len(), 2);
}

/// #824: « Sucre en poudre » scanned, its pack 1 kg, held in kilograms; the
/// list's 800 g are pre-filled as they are, with the packs they come to,
/// proposed into the scanned line, and enter it as 0,8 kg.
#[sqlx::test]
async fn a_receipt_enters_a_scanned_line_in_its_unit(db: PgPool) {
    let router = test_router(db.clone());
    let cookie =
        register_verify_login(&router, &db, "rcv-packs@example.test", "owner-password1").await;
    let group_id = create_group(&router, &cookie, "Foyer").await;
    // What a scan would have cached (#402), written directly: the test
    // must not reach Open Food Facts.
    sqlx::query("INSERT INTO off_products (code, name, quantity) VALUES ($1, $2, $3)")
        .bind("3017620422003")
        .bind("Sucre en poudre")
        .bind("1 kg")
        .execute(&db)
        .await
        .unwrap();
    let sugar = stock(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Sucre en poudre", "quantity": 1.0, "unit": "kg", "barcode": "3017620422003"}),
    )
    .await;
    // The same name and unit, without a barcode: entered as typed.
    let flour = stock(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Farine", "quantity": 1.0, "unit": "kg"}),
    )
    .await;
    let sugar_item = checked(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Sucre en poudre", "quantity": 800.0, "unit": "g"}),
    )
    .await;
    let flour_item = checked(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Farine", "quantity": 500.0, "unit": "g"}),
    )
    .await;

    let proposed = proposals(&router, &cookie, &group_id).await;
    let line = |id: &str| {
        proposed
            .iter()
            .find(|p| p["grocery_item_id"] == id)
            .unwrap()
            .clone()
    };
    let s = line(&sugar_item);
    assert_eq!(
        (s["quantity"].clone(), s["unit"].clone()),
        (json!(800.0), json!("g"))
    );
    assert_eq!(s["mode"], "merge");
    assert_eq!(s["stock_item"]["id"], sugar.as_str());
    assert_eq!(
        s["pack"],
        json!({"count": 1, "size": {"quantity": 1.0, "unit": "kg"}})
    );
    let f = line(&flour_item);
    assert_eq!(f["mode"], "new", "{f:?}");
    assert!(f.get("pack").is_none(), "{f:?}");

    let res = receive(
        &router,
        &cookie,
        &group_id,
        json!([
            {"grocery_item_id": sugar_item, "quantity": 800.0, "unit": "g", "mode": "merge"},
            {"grocery_item_id": flour_item},
        ]),
    )
    .await;
    assert_status(&res, StatusCode::OK);
    let stock = stock_items(&router, &cookie, &group_id).await;
    let held = |name: &str| -> Vec<(f64, String)> {
        stock
            .iter()
            .filter(|s| s["name"] == name)
            .map(|s| {
                (
                    s["quantity"].as_f64().unwrap(),
                    s["unit"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    };
    assert_eq!(held("Sucre en poudre"), vec![(1.8, "kg".to_string())]);
    let mut flours = held("Farine");
    flours.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    assert_eq!(
        flours,
        vec![(1.0, "kg".to_string()), (500.0, "g".to_string())],
        "{flour}"
    );
}

/// The family's links, name → tag (#1137).
async fn links(router: &axum::Router, cookie: &str, group_id: &str) -> Vec<(String, String)> {
    let res = call(
        router,
        Method::GET,
        &format!("/groups/{group_id}/ingredient-links"),
        Some(cookie),
        None,
    )
    .await;
    assert_status(&res, StatusCode::OK);
    json_body(res).await["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            (
                l["name"].as_str().unwrap().to_string(),
                l["tag"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

async fn link(router: &axum::Router, cookie: &str, group_id: &str, name: &str, tag: &str) {
    let res = call(
        router,
        Method::PUT,
        &format!("/groups/{group_id}/ingredient-links/{name}"),
        Some(cookie),
        Some(json!({ "tag": tag })),
    )
    .await;
    assert_status(&res, StatusCode::OK);
}

/// #1137: the type proposed for each article — its name's link, else the
/// type of the scanned line it would merge into, else none.
#[sqlx::test]
async fn the_get_proposes_each_article_s_type(db: PgPool) {
    let router = test_router(db.clone());
    let cookie =
        register_verify_login(&router, &db, "rcv-type-get@example.test", "owner-password1").await;
    let group_id = create_group(&router, &cookie, "Foyer").await;
    // What a scan would have cached (#402), written directly: the test
    // must not reach Open Food Facts.
    sqlx::query("INSERT INTO off_products (code, name, categories_tags) VALUES ($1, $2, $3)")
        .bind("3017620422003")
        .bind("Lait demi-écrémé")
        .bind(vec!["en:milks", "en:semi-skimmed-milks"])
        .execute(&db)
        .await
        .unwrap();
    stock(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Lait", "quantity": 1.0, "unit": "L", "barcode": "3017620422003"}),
    )
    .await;
    link(&router, &cookie, &group_id, "Lessive", "non-food").await;
    let milk = checked(
        &router,
        &cookie,
        &group_id,
        json!({"name": "lait", "quantity": 1.0, "unit": "L"}),
    )
    .await;
    let washing = checked(&router, &cookie, &group_id, json!({"name": "Lessive"})).await;
    let bread = checked(&router, &cookie, &group_id, json!({"name": "Pain"})).await;

    let proposed = proposals(&router, &cookie, &group_id).await;
    let line = |id: &str| {
        proposed
            .iter()
            .find(|p| p["grocery_item_id"] == id)
            .unwrap()
            .clone()
    };
    let m = line(&milk);
    assert_eq!(m["mode"], "merge", "{m}");
    assert_eq!(
        m["item_type"],
        json!({"tag": "en:semi-skimmed-milks", "label": "Laits demi-écrémés", "from_link": false})
    );
    assert_eq!(
        line(&washing)["item_type"],
        json!({"tag": "non-food", "label": "Non alimentaire", "from_link": true})
    );
    // Neither a link nor a line to merge into: the type read from the
    // name, to be confirmed (#1138).
    assert_eq!(
        line(&bread)["item_type"],
        json!({"tag": "en:breads", "label": "Pains", "from_link": false, "guess": "name"})
    );

    // The name's link comes before the line's type.
    link(&router, &cookie, &group_id, "Lait", "en:milks").await;
    let proposed = proposals(&router, &cookie, &group_id).await;
    let m = proposed
        .iter()
        .find(|p| p["grocery_item_id"] == milk)
        .unwrap();
    assert_eq!(m["item_type"]["tag"], "en:milks");
    assert_eq!(m["item_type"]["from_link"], true);
}

/// #1137 (user arbitration of 2026-12-16): an article that makes a new line
/// writes its type as its name's link; one added to an existing line leaves
/// that line's type as it is.
#[sqlx::test]
async fn a_new_line_writes_its_type_and_a_merge_leaves_the_line_s(db: PgPool) {
    let router = test_router(db.clone());
    let cookie = register_verify_login(
        &router,
        &db,
        "rcv-type-post@example.test",
        "owner-password1",
    )
    .await;
    let group_id = create_group(&router, &cookie, "Foyer").await;
    stock(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Riz", "quantity": 1.0, "unit": "kg"}),
    )
    .await;
    link(&router, &cookie, &group_id, "Riz", "en:pastas").await;
    let rice = checked(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Riz", "quantity": 1.0, "unit": "kg"}),
    )
    .await;
    let washing = checked(&router, &cookie, &group_id, json!({"name": "Lessive"})).await;
    let pasta = checked(&router, &cookie, &group_id, json!({"name": "Spaghetti"})).await;
    let bread = checked(&router, &cookie, &group_id, json!({"name": "Pain"})).await;

    let res = receive(
        &router,
        &cookie,
        &group_id,
        json!([
            {"grocery_item_id": rice, "mode": "merge", "item_type": "non-food"},
            {"grocery_item_id": washing, "item_type": "non-food"},
            {"grocery_item_id": pasta, "mode": "new", "item_type": "en:pastas"},
            {"grocery_item_id": bread, "item_type": " "},
        ]),
    )
    .await;
    assert_status(&res, StatusCode::OK);
    let mut held = links(&router, &cookie, &group_id).await;
    held.sort();
    assert_eq!(
        held,
        vec![
            ("Lessive".to_string(), "non-food".to_string()),
            ("Riz".to_string(), "en:pastas".to_string()),
            ("Spaghetti".to_string(), "en:pastas".to_string()),
        ]
    );
    assert!(grocery_ids(&router, &cookie, &group_id).await.is_empty());
}

/// #1137: a type no link takes refuses the lot, whatever the article's
/// mode; nothing is received, no link written.
#[sqlx::test]
async fn a_type_refused_receives_nothing(db: PgPool) {
    let router = test_router(db.clone());
    let cookie =
        register_verify_login(&router, &db, "rcv-type-bad@example.test", "owner-password1").await;
    let group_id = create_group(&router, &cookie, "Foyer").await;
    stock(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Riz", "quantity": 1.0, "unit": "kg"}),
    )
    .await;
    let rice = checked(
        &router,
        &cookie,
        &group_id,
        json!({"name": "Riz", "quantity": 1.0, "unit": "kg"}),
    )
    .await;
    let washing = checked(&router, &cookie, &group_id, json!({"name": "Lessive"})).await;
    for lot in [
        json!([
            {"grocery_item_id": washing, "item_type": "non-food"},
            {"grocery_item_id": rice, "mode": "new", "item_type": "en:not-a-category"},
        ]),
        json!([
            {"grocery_item_id": washing, "item_type": "non-food"},
            {"grocery_item_id": rice, "mode": "merge", "item_type": "en:not-a-category"},
        ]),
    ] {
        let res = receive(&router, &cookie, &group_id, lot).await;
        assert_status(&res, StatusCode::BAD_REQUEST);
        assert_eq!(error_code(res).await, "unknown_tag");
    }
    assert_eq!(grocery_ids(&router, &cookie, &group_id).await.len(), 2);
    assert_eq!(stock_items(&router, &cookie, &group_id).await.len(), 1);
    assert!(links(&router, &cookie, &group_id).await.is_empty());
}
