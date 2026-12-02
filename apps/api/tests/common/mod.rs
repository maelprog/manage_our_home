use lettre::{AsyncSmtpTransport, Tokio1Executor};
use manage_our_home::email::{EmailSender, Outbox};
use manage_our_home::{build_router, AppState};
use oauth2::basic::BasicClient;
use oauth2::{AuthUrl, ClientId, ClientSecret, RedirectUrl, TokenUrl};
use sqlx::PgPool;

/// Builds an `AppState`/router for tests. Email sending targets an
/// unreachable local relay on purpose — handlers log and swallow send
/// failures rather than failing the request, so tests exercise the DB
/// behavior without needing a real mail server.
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (clippy sees each test binary's copy separately, and flags
// helpers unused by that particular binary as dead code).
/// An FCM sender with the test service account
/// (`tests/fixtures/fcm/service_account.json`), its token endpoint and
/// FCM's API both at `base_url` (`/token`, `/v1/projects/…`) (#1003).
#[allow(dead_code)]
pub fn test_fcm_sender(base_url: &str) -> manage_our_home::notifications::fcm::FcmSender {
    let config = manage_our_home::notifications::fcm::FcmConfig::new(
        "manage-our-home-test",
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/fcm/service_account.json"
        ),
    )
    .unwrap();
    manage_our_home::notifications::fcm::FcmSender::load(&config)
        .unwrap()
        .with_endpoints(&format!("{base_url}/token"), base_url)
}

/// The FCM sender of a test of the web push alone (#1003): none.
#[allow(dead_code)]
pub type NoFcm = fn(
    String,
    manage_our_home::notifications::fcm::Message,
) -> std::future::Ready<manage_our_home::notifications::push::PushOutcome>;
#[allow(dead_code)]
pub const NO_FCM: Option<&NoFcm> = None;

/// The web push of a test of FCM alone (#1003), as `None::<&NoWeb>`.
#[allow(dead_code)]
pub type NoWeb = fn(
    String,
    i64,
    Option<manage_our_home::notifications::push::Payload>,
) -> std::future::Ready<manage_our_home::notifications::push::PushOutcome>;

#[allow(dead_code)]
pub fn test_state(db: PgPool) -> AppState {
    let google_oauth = BasicClient::new(ClientId::new("test-client-id".into()))
        .set_client_secret(ClientSecret::new("test-client-secret".into()))
        .set_auth_uri(AuthUrl::new("https://accounts.google.com/o/oauth2/v2/auth".into()).unwrap())
        .set_token_uri(TokenUrl::new("https://oauth2.googleapis.com/token".into()).unwrap())
        .set_redirect_uri(
            RedirectUrl::new("http://localhost:8080/auth/google/callback".into()).unwrap(),
        );

    let smtp = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous("127.0.0.1")
        .port(1)
        .build();
    let email = EmailSender::new(smtp, "noreply@example.test".parse().unwrap());

    let runtime_db = runtime_pool(&db);
    // Built from the handlers' pool, as in `main.rs` — the login throttle
    // opens its own on the same options (#454): two states built on one
    // database share their login counters (#427), and the counters of the
    // other limits (#428).
    let pseudonyms = manage_our_home::auth::throttle::Pseudonyms::new("test-login-throttle-key");
    let login_throttle = login_throttle(
        &runtime_db,
        pseudonyms.clone(),
        manage_our_home::auth::throttle::POOL_SIZE,
    );
    let csp_report_throttle = csp_report_throttle(
        &runtime_db,
        pseudonyms.clone(),
        manage_our_home::csp_report_throttle::POOL_SIZE,
    );
    // The recipe import, Open Food Facts and the recipe library share a pool
    // of their own, and the "account exists" notice has one to itself, as
    // in `main.rs` (#483).
    let rate_limit_db = manage_our_home::db::pool_beside(
        runtime_pool_options(),
        &runtime_db,
        manage_our_home::rate_limit::POOL_SIZE,
    );
    let off_throttle = std::sync::Arc::new(manage_our_home::stocks::openfoodfacts::Throttle::new(
        rate_limit_db.clone(),
        pseudonyms.clone(),
    ));
    let recipe_import_throttle =
        std::sync::Arc::new(manage_our_home::recipes::import::ImportThrottle::new(
            rate_limit_db.clone(),
            pseudonyms.clone(),
        ));
    let receipt_throttle =
        std::sync::Arc::new(manage_our_home::receipts::routes::ReceiptThrottle::new(
            rate_limit_db.clone(),
            pseudonyms.clone(),
        ));
    let library_throttle = std::sync::Arc::new(
        manage_our_home::recipes::library::LibraryThrottle::new(rate_limit_db, pseudonyms.clone()),
    );
    let account_exists_throttle = std::sync::Arc::new(
        manage_our_home::auth::account_exists_notice::NoticeThrottle::new(
            manage_our_home::db::pool_beside(
                runtime_pool_options(),
                &runtime_db,
                manage_our_home::auth::account_exists_notice::POOL_SIZE,
            ),
            pseudonyms.clone(),
        ),
    );
    let google_sign_in_throttle =
        std::sync::Arc::new(manage_our_home::auth::google_id_token::SignInThrottle::new(
            manage_our_home::db::pool_beside(
                runtime_pool_options(),
                &runtime_db,
                manage_our_home::auth::google_id_token::POOL_SIZE,
            ),
            pseudonyms,
        ));
    AppState {
        message_hubs: manage_our_home::messagerie::MessageHub::new(
            runtime_db.clone(),
            "test-message-encryption-key",
        ),
        db: runtime_db,
        admin_db: db,
        google_oauth,
        google_userinfo_url: manage_our_home::auth::oauth_google::GOOGLE_USERINFO_URL.into(),
        // Nothing listens there: no test reaches Google's real keys. The
        // native sign-in's tests (`google_id_token_flow`) serve their own.
        google_id_token: std::sync::Arc::new(
            manage_our_home::auth::google_id_token::IdTokenVerifier::new(
                "test-client-id",
                "http://127.0.0.1:1/certs",
            ),
        ),
        google_sign_in_throttle,
        email,
        public_base_url: "http://localhost:8080".into(),
        frontend_base_url: "http://localhost:5173".into(),
        oauth_encryption_key: "test-encryption-key".into(),
        message_encryption_key: "test-message-encryption-key".into(),
        calendar_feed_encryption_key: "test-calendar-feed-encryption-key".into(),
        // Production default; tests that exercise the WS membership recheck
        // (AC #7) override this on their own state to keep the bound short.
        message_ws_recheck_interval: std::time::Duration::from_secs(30),
        secure_cookies: false,
        // Off, as in production; tests/openapi_flow.rs turns it on.
        api_docs_enabled: false,
        storage: test_storage(),
        // No socket behind these requests (the router is driven directly),
        // so there is no peer to trust and `X-Forwarded-For` is ignored:
        // every test client resolves to the unspecified address. Tests
        // that need several distinct clients build their own state.
        trusted_proxies: std::sync::Arc::new(manage_our_home::client_ip::TrustedProxies::none()),
        login_throttle,
        csp_report_throttle,
        login_branches: std::sync::Arc::new(
            manage_our_home::auth::timing::BranchCounters::default(),
        ),
        // Production values; the body-bound flow tests (#219) shorten them
        // on their own state.
        body_read_limits: manage_our_home_http_guard::BodyReadLimits::PRODUCTION,
        upload_gate: manage_our_home_http_guard::UploadGate::production(),
        // Notifications on, with a key made for the tests: a device can
        // subscribe. Tests of a server without a key build their own state.
        push: Some(std::sync::Arc::new(
            manage_our_home::notifications::push::Vapid::new(
                TEST_VAPID_PRIVATE_KEY,
                "mailto:admin@example.test",
            )
            .unwrap(),
        )),
        // The Android app's notifications on (#1002): a token can be
        // registered. Nothing listens where it sends (#1003): no test
        // reaches Google. Tests of a server without FCM build their own
        // state; `fcm_push_flow` points its own at a local stand-in.
        fcm: Some(std::sync::Arc::new(test_fcm_sender("http://127.0.0.1:1"))),
        // Nothing listens there: no test reaches the real Open Food Facts.
        // The scan tests that need an answer point this at a local stub.
        openfoodfacts_base_url: "http://127.0.0.1:1".into(),
        off_throttle,
        recipe_import_client: manage_our_home::outbound_http::recipe_import_client().clone(),
        recipe_import_throttle,
        library_throttle,
        receipt_throttle,
        account_exists_throttle,
        // No floor, so that the hundreds of registrations the suite makes
        // do not each wait for it; the production deadlines. The floor's
        // own tests (`auth_response_floor_flow`, #571) set theirs.
        auth_response_floor: manage_our_home::auth::response_floor::ResponseFloor::new(
            std::time::Duration::ZERO,
        ),
        shutdown: manage_our_home_http_guard::Shutdown::new(),
    }
}

/// [`test_state`] whose emails land in the returned [`Outbox`] instead of
/// an unreachable relay, for the tests that follow the link a handler
/// mailed (#364).
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub fn test_router_with_outbox(db: PgPool) -> (axum::Router, Outbox) {
    let mut state = test_state(db);
    let (email, outbox) = EmailSender::in_memory("noreply@example.test".parse().unwrap());
    state.email = email;
    (build_router(state), outbox)
}

/// The token of the link `prefix…` in the latest email sent to `to`: the
/// characters after `prefix` up to the first one a token cannot hold
/// (unpadded base64url). Panics when no email went to `to`, or when its
/// body has no such link.
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub fn mailed_token(outbox: &Outbox, to: &str, prefix: &str) -> String {
    let emails = outbox.emails();
    let email = emails
        .iter()
        .rev()
        .find(|e| e.to == to)
        .unwrap_or_else(|| panic!("no email sent to {to}"));
    let (_, rest) = email
        .body
        .split_once(prefix)
        .unwrap_or_else(|| panic!("no link {prefix}… in the email to {to}: {}", email.body));
    let token: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    assert!(
        !token.is_empty(),
        "empty token after {prefix} in the email to {to}"
    );
    token
}

/// A P-256 scalar for the tests' VAPID identity (unpadded base64url).
#[allow(dead_code)]
pub const TEST_VAPID_PRIVATE_KEY: &str = "Yh8ZQ5n5k3t3c0mKXJ6tJd0w9p1n8uQ2xB4vV7rL0aE";

/// The pool the handlers serve requests from (`AppState::db`).
///
/// By default it is the `#[sqlx::test]` pool itself, whose role is
/// `DATABASE_URL`'s: a superuser in CI, which bypasses RLS. A handler that
/// reads through the bare pool, without `app.user_id` set, sees the whole
/// database there and nothing in production (#113, #207, #208).
///
/// When `FLOW_TEST_RUNTIME_ROLE` is set (CI job `test`, #213, #311),
/// the handlers reach the same throwaway database as that role instead, as
/// apps/api/README.md prescribes for `DATABASE_URL`. The test body keeps the
/// harness pool for its fixtures and assertions, and so does `admin_db`,
/// whose production role bypasses RLS too. The role's table grants come from
/// default privileges the job declares in `template1`, since every test
/// database is created after the role.
///
/// Each connection checks its own role and refuses to open if it bypasses
/// RLS, so a misconfigured job fails every request instead of passing on a
/// superuser connection.
fn runtime_pool(db: &PgPool) -> PgPool {
    runtime_pool_sized(db, 5)
}

/// [`runtime_pool`] with room for `max_connections` under the runtime role,
/// for a test that holds more transactions open at once than the default
/// five (`attachment_upload_memory_flow`, #249). Without the role, `db`
/// itself, whose own bound applies.
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub fn runtime_pool_sized(db: &PgPool, max_connections: u32) -> PgPool {
    let Ok(role) = std::env::var("FLOW_TEST_RUNTIME_ROLE") else {
        return db.clone();
    };
    let password = std::env::var("FLOW_TEST_RUNTIME_ROLE_PASSWORD")
        .expect("FLOW_TEST_RUNTIME_ROLE is set without FLOW_TEST_RUNTIME_ROLE_PASSWORD");
    let options = (*db.connect_options())
        .clone()
        .username(&role)
        .password(&password);
    runtime_pool_options()
        // The bounds `#[sqlx::test]` gives its own pool: this one comes on
        // top of it, against the server's connection limit.
        .max_connections(max_connections)
        .connect_lazy_with(options)
}

/// The login throttle of a test state, on the handlers' pool `handlers` as
/// `main.rs` builds it — a pool of its own on the same connect options, of
/// `pool_size` connections — with [`runtime_pool_options`] in place of the
/// production ones (#454, #482).
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub fn login_throttle(
    handlers: &PgPool,
    pseudonyms: manage_our_home::auth::throttle::Pseudonyms,
    pool_size: u32,
) -> std::sync::Arc<manage_our_home::auth::throttle::LoginThrottle> {
    std::sync::Arc::new(
        manage_our_home::auth::throttle::LoginThrottle::with_options(
            runtime_pool_options(),
            handlers,
            pseudonyms,
            pool_size,
        ),
    )
}

/// The `POST /csp-report` limit of a test state, on the handlers' pool
/// `handlers` as `main.rs` builds it — a pool of its own on the same
/// connect options, of `pool_size` connections — with
/// [`runtime_pool_options`] in place of the production ones (#483).
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub fn csp_report_throttle(
    handlers: &PgPool,
    pseudonyms: manage_our_home::auth::throttle::Pseudonyms,
    pool_size: u32,
) -> std::sync::Arc<manage_our_home::csp_report_throttle::ReportThrottle> {
    std::sync::Arc::new(
        manage_our_home::csp_report_throttle::ReportThrottle::with_options(
            runtime_pool_options(),
            handlers,
            pseudonyms,
            pool_size,
        ),
    )
}

/// How many backends of this test's database wait on a lock
/// (`pg_locks.granted = false`), of `locktype` if given.
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub async fn lock_waiters(db: &PgPool, locktype: Option<&str>) -> i64 {
    sqlx::query_scalar(
        "SELECT count(DISTINCT l.pid)
           FROM pg_locks l JOIN pg_stat_activity a ON a.pid = l.pid
          WHERE NOT l.granted AND a.datname = current_database()
            AND ($1::text IS NULL OR l.locktype = $1)",
    )
    .bind(locktype)
    .fetch_one(db)
    .await
    .unwrap()
}

/// Waits until at least `n` backends of this test's database wait on a
/// lock (see [`lock_waiters`]). A test that needs requests parked on a lock
/// before it goes on synchronises on this, not on a sleep: on a slow
/// machine a sleep can end before they get there.
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub async fn wait_for_lock_waiters(db: &PgPool, locktype: Option<&str>, n: i64) {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let waiting = lock_waiters(db, locktype).await;
        if waiting >= n {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "{waiting} backend(s) waiting on a lock, expected {n}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

/// The options of a pool the handlers' code runs on in a test: idle
/// connections closed after a second, and — under `FLOW_TEST_RUNTIME_ROLE`
/// — a connection that bypasses RLS refused (see [`runtime_pool`]).
fn runtime_pool_options() -> sqlx::postgres::PgPoolOptions {
    let options =
        sqlx::postgres::PgPoolOptions::new().idle_timeout(Some(std::time::Duration::from_secs(1)));
    if std::env::var("FLOW_TEST_RUNTIME_ROLE").is_err() {
        return options;
    }
    options.after_connect(|conn, _| {
        Box::pin(async move {
            let bypasses: bool = sqlx::query_scalar(
                "SELECT rolsuper OR rolbypassrls FROM pg_roles WHERE rolname = current_user",
            )
            .fetch_one(&mut *conn)
            .await?;
            if bypasses {
                return Err(sqlx::Error::Configuration(
                    "FLOW_TEST_RUNTIME_ROLE bypasses RLS".into(),
                ));
            }
            Ok(())
        })
    })
}

/// Points at an unreachable local MinIO endpoint on purpose — most tests
/// never touch object storage, and the ones that assert on a *failing*
/// storage (the delete-ordering guards) want exactly this.
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
fn test_storage() -> manage_our_home::storage::Storage {
    manage_our_home::storage::Storage::new(
        minio_client("http://127.0.0.1:1", "test", "test"),
        "test-bucket".into(),
    )
}

fn minio_client(endpoint: &str, access_key: &str, secret_key: &str) -> aws_sdk_s3::Client {
    use aws_credential_types::Credentials;
    use aws_sdk_s3::config::{BehaviorVersion, Region};

    let credentials = Credentials::new(access_key, secret_key, None, None, "minio-static");
    let config = aws_sdk_s3::config::Builder::new()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new("us-east-1"))
        .endpoint_url(endpoint)
        .credentials_provider(credentials)
        .force_path_style(true)
        .build();
    aws_sdk_s3::Client::from_conf(config)
}

/// A real MinIO client, when the suite runs against one (CI's `test` job
/// starts one; see `.github/workflows/ci.yml`). Tests that need to assert
/// on the actual stored bytes — not just on the metadata rows — skip
/// themselves when this returns `None`, so `cargo test` still passes on a
/// checkout with nothing but Postgres.
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub fn real_minio_from_env() -> Option<(aws_sdk_s3::Client, String)> {
    let endpoint = std::env::var("MINIO_ENDPOINT").ok()?;
    let access_key = std::env::var("MINIO_ACCESS_KEY").ok()?;
    let secret_key = std::env::var("MINIO_SECRET_KEY").ok()?;
    let bucket = std::env::var("MINIO_BUCKET").ok()?;
    Some((minio_client(&endpoint, &access_key, &secret_key), bucket))
}

/// Router whose `AppState` talks to the given object storage, for the few
/// tests that upload real bytes (see `real_minio_from_env`).
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub fn test_router_with_storage(
    db: PgPool,
    storage: manage_our_home::storage::Storage,
) -> axum::Router {
    let mut state = test_state(db);
    state.storage = storage;
    build_router(state)
}

// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub fn test_router(db: PgPool) -> axum::Router {
    build_router(test_state(db))
}

/// [`test_router`] whose handlers' pool holds `max_connections`
/// ([`runtime_pool_sized`]): for a test that keeps more requests in their
/// transactions at once than the default five.
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub fn test_router_sized(db: PgPool, max_connections: u32) -> axum::Router {
    let mut state = test_state(db.clone());
    state.db = runtime_pool_sized(&db, max_connections);
    build_router(state)
}

/// Waits until `n` backends of this test's database wait on a lock, then
/// returns how many of them wait on `table` itself — the others wait on a
/// row. Panics after 10 seconds.
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub async fn waiting_on_table(db: &PgPool, n: i64, table: &str) -> i64 {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let (waiting, on_table): (i64, i64) = sqlx::query_as(
            "SELECT count(*), count(*) FILTER (WHERE l.locktype = 'relation'
                                                 AND l.relation = $1::regclass)
             FROM pg_locks l JOIN pg_stat_activity a ON a.pid = l.pid
             WHERE NOT l.granted AND a.datname = current_database()",
        )
        .bind(table)
        .fetch_one(db)
        .await
        .unwrap();
        if waiting >= n {
            return on_table;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{waiting} of {n} requests waiting on a lock after 10 s"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

use axum::body::Body;
use axum::http::{header, Method, Request, Response, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub async fn call(
    router: &axum::Router,
    method: Method,
    uri: &str,
    cookie: Option<&str>,
    body: Option<serde_json::Value>,
) -> Response<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(c) = cookie {
        builder = builder.header(header::COOKIE, c);
    }
    let body = match body {
        Some(v) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(serde_json::to_vec(&v).unwrap())
        }
        None => Body::empty(),
    };
    let request = builder.body(body).unwrap();
    router.clone().oneshot(request).await.unwrap()
}

/// Posts a single `file` field as `multipart/form-data`, the shape
/// `upload_attachment` reads. Hand-rolled because the suite has no
/// multipart client and one field needs no more than this.
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub async fn call_upload(
    router: &axum::Router,
    uri: &str,
    cookie: &str,
    filename: &str,
    bytes: &[u8],
) -> Response<Body> {
    call_multipart(router, Method::POST, uri, cookie, filename, bytes).await
}

/// [`call_upload`] with another method: `PUT /me/avatar` (#467).
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub async fn call_multipart(
    router: &axum::Router,
    method: Method,
    uri: &str,
    cookie: &str,
    filename: &str,
    bytes: &[u8],
) -> Response<Body> {
    const BOUNDARY: &str = "----manageourhometestboundary";

    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());

    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::COOKIE, cookie)
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(Body::from(body))
        .unwrap();
    router.clone().oneshot(request).await.unwrap()
}

// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub fn set_cookie(response: &Response<Body>) -> Option<String> {
    response
        .headers()
        .get(header::SET_COOKIE)
        .map(|v| v.to_str().unwrap().split(';').next().unwrap().to_string())
}

/// The `sessions.id` behind a `name=<token>` cookie pair as [`set_cookie`]
/// returns it. The cookie carries a token the table only keeps the hash of
/// (#222), so the row is found the way `AuthUser` finds it.
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub async fn session_id_of(db: &PgPool, cookie: &str) -> uuid::Uuid {
    let (_, token) = cookie.split_once('=').expect("a name=value cookie pair");
    let hash = manage_our_home::auth::token::token_hash(token).expect("a session token");
    sqlx::query_scalar("SELECT id FROM sessions WHERE token_hash = $1")
        .bind(&hash[..])
        .fetch_one(db)
        .await
        .unwrap()
}

/// Opens a session for `user_id` straight in the table, without a login,
/// and returns the `session_id=<token>` pair that names it (#222).
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub async fn insert_session(db: &PgPool, user_id: uuid::Uuid) -> String {
    let token = manage_our_home::auth::token::new_token();
    sqlx::query(
        "INSERT INTO sessions (user_id, expires_at, token_hash)
         VALUES ($1, now() + interval '1 day', $2)",
    )
    .bind(user_id)
    .bind(&token.hash()[..])
    .execute(db)
    .await
    .unwrap();
    format!("session_id={}", token.value())
}

/// A usable token for the latest row of `table` (`email_verification_tokens`
/// or `password_reset_tokens`) belonging to `email`. The table keeps only
/// the hash of the token the api mailed out (#335), so it cannot be read
/// back: a fresh token's hash replaces the row's, and the fresh token is
/// returned. The row keeps its owner, expiry and state.
#[allow(dead_code)]
async fn rekey_latest_token(db: &PgPool, table: &str, email: &str) -> String {
    let token = manage_our_home::auth::token::new_token();
    let rekeyed = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE {table} SET token_hash = $2
         WHERE token_hash = (
             SELECT t.token_hash FROM {table} t JOIN users u ON u.id = t.user_id
             WHERE u.email = $1 ORDER BY t.created_at DESC LIMIT 1
         )"
    )))
    .bind(email)
    .bind(&token.hash()[..])
    .execute(db)
    .await
    .unwrap()
    .rows_affected();
    assert_eq!(rekeyed, 1, "no {table} row for {email}");
    token.value().to_owned()
}

/// The verification link's token for `email`'s latest verification request
/// (see [`rekey_latest_token`]).
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub async fn verification_token(db: &PgPool, email: &str) -> String {
    rekey_latest_token(db, "email_verification_tokens", email).await
}

/// The reset link's token for `email`'s latest password reset request
/// (see [`rekey_latest_token`]).
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub async fn reset_token(db: &PgPool, email: &str) -> String {
    rekey_latest_token(db, "password_reset_tokens", email).await
}

// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub async fn json_body(response: Response<Body>) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null)
}

// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub fn assert_status(response: &Response<Body>, expected: StatusCode) {
    assert_eq!(response.status(), expected, "unexpected status code");
}

/// A pool connected as a fresh `NOSUPERUSER NOBYPASSRLS` login role with
/// the grants apps/api/README.md prescribes for `DATABASE_URL`. The
/// `#[sqlx::test]` pool is the harness role, which bypasses RLS: a handler
/// driven through it cannot tell a policy that filters correctly from one
/// that filters nothing, or everything (issue #113).
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub async fn prescribed_role_pool(db: &PgPool) -> (String, PgPool) {
    let role = format!("app_flow_role_{}", uuid::Uuid::new_v4().simple());
    for statement in [
        format!("CREATE ROLE {role} LOGIN PASSWORD 'flow-test-password' NOSUPERUSER NOBYPASSRLS"),
        format!("GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO {role}"),
        format!("GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO {role}"),
        // 0019 (#140): the export's two cross-family functions are not
        // executable by PUBLIC, and this role is created after the migration.
        format!(
            "GRANT EXECUTE ON FUNCTION account_export_group_ids(), \
             account_export_received_invitations() TO {role}"
        ),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(statement))
            .execute(db)
            .await
            .unwrap();
    }
    let options = (*db.connect_options())
        .clone()
        .username(&role)
        .password("flow-test-password");
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await
        .unwrap();
    (role, pool)
}

/// Closes the pool `prescribed_role_pool` opened and drops the role it
/// created, which the `#[sqlx::test]` teardown does not do on its own:
/// roles are cluster-wide, the throwaway database is not.
// TODO: remove #[allow(dead_code)] once every integration test binary uses
// this helper (see note on test_state above).
#[allow(dead_code)]
pub async fn drop_prescribed_role(db: &PgPool, pool: PgPool, role: &str) {
    pool.close().await;
    for statement in [format!("DROP OWNED BY {role}"), format!("DROP ROLE {role}")] {
        sqlx::query(sqlx::AssertSqlSafe(statement))
            .execute(db)
            .await
            .unwrap();
    }
}

/// The family threshold of the edit bars (#866).
pub mod thresholds;
