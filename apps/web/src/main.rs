mod app;
mod assets;
mod body_bounds;
mod brand;
mod client_ip;
// The CSP guard (#141, #325). Test-only: it embeds infra/Caddyfile, which
// sets the policy, and holds the markup emitted here to it — no inline script.
#[cfg(test)]
mod csp;
// The DESIGN.md journal guard (#95). Test-only: it embeds the document
// and its lock file, neither of which belongs in the shipped binary.
#[cfg(test)]
mod design_journal;
mod edit_rule;
mod family;
// The guard against a GET route that writes (#414). Test-only: it reads
// this crate's own source.
#[cfg(test)]
mod get_side_effects;
// The counting allocator of the memory tests (#250, #402). Test-only.
#[cfg(test)]
mod heap_count;
mod icons;
mod layout;
mod lenient_query;
mod mobile_app;
mod return_to;
mod routes;
mod state;
mod theme;

use axum::routing::{get, post};
use axum::Router;

use state::AppState;

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt::init();

    let api_internal_base_url = std::env::var("API_INTERNAL_BASE_URL")
        .unwrap_or_else(|_| "http://localhost:8080".to_string());
    let api_public_base_url =
        std::env::var("API_PUBLIC_BASE_URL").unwrap_or_else(|_| "/api".to_string());
    let bind_addr = std::env::var("WEB_BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:3000".to_string());
    // How long a stop may take (#424): a malformed value refuses to start
    // rather than surface at the first SIGTERM.
    let shutdown_grace = manage_our_home_http_guard::shutdown::grace_period(
        std::env::var(manage_our_home_http_guard::shutdown::GRACE_VAR)
            .ok()
            .as_deref(),
    )
    .unwrap_or_else(|e| panic!("{e}"));

    let state = AppState {
        http: reqwest::Client::new(),
        api_internal_base_url,
        api_public_base_url,
        body_read_limits: manage_our_home_http_guard::BodyReadLimits::PRODUCTION,
        upload_gate: manage_our_home_http_guard::UploadGate::production(),
        shutdown: manage_our_home_http_guard::Shutdown::new(),
    };

    let shutdown = state.shutdown.clone();
    let app = build_router(state);

    tracing::info!(%bind_addr, "starting manage_our_home_web");
    let listener = tokio::net::TcpListener::bind(&bind_addr).await.unwrap();
    // On SIGTERM: `/readyz` turns 503, the listener closes and the requests
    // in flight finish, within `shutdown_grace` (#424). `serve` also puts
    // the peer address in each request's extensions. `/login` appends it to
    // the `X-Forwarded-For` it relays to apps/api, which is the only way
    // apps/api can tell one browser from another behind this SSR layer
    // (#178).
    manage_our_home_http_guard::shutdown::serve(
        listener,
        app,
        shutdown,
        manage_our_home_http_guard::shutdown::terminate_signal(),
        shutdown_grace,
    )
    .await
    .unwrap();
    tracing::info!("stopped");
}

/// Every route of apps/web, with its state. A function of its own so the
/// tests can drive the real router, middleware included.
fn build_router(state: AppState) -> Router {
    let body_guard = manage_our_home_http_guard::BodyGuard {
        limits: state.body_read_limits,
        render: body_bounds::body_read_timeout_page,
    };
    // Every form post (#223), `/login` and `/register` first: they need no
    // session, so `SameSite` cannot stop a login CSRF. No trusted origin:
    // apps/web does not know its public URL, and needs none — a browser's
    // own pages are `Sec-Fetch-Site: same-origin`, or, on a browser too old
    // for it, carry an `Origin` whose host is the request's `Host`.
    let origin_guard = manage_our_home_http_guard::OriginGuard {
        trusted_origin: None,
        render: body_bounds::cross_origin_page,
    };

    Router::new()
        // The self-hosted fonts (#67). Merged first because it is the one
        // group of routes that needs no session and no state.
        .merge(assets::router())
        .route("/", get(routes::home::get))
        .route("/logout", post(routes::home::logout))
        .route("/auth/google/callback", get(routes::home::google_callback))
        .route(
            "/register",
            get(routes::auth::register::get).post(routes::auth::register::post),
        )
        .route(
            "/register/check-email",
            get(routes::auth::register::check_email),
        )
        .route("/verify-email", get(routes::auth::verify_email::get))
        .route(
            "/verify-email/resend",
            get(routes::auth::resend_verification::get)
                .post(routes::auth::resend_verification::post),
        )
        .route(
            "/login",
            get(routes::auth::login::get).post(routes::auth::login::post),
        )
        .route(
            "/forgot-password",
            get(routes::auth::forgot_password::get).post(routes::auth::forgot_password::post),
        )
        .route(
            "/reset-password",
            get(routes::auth::reset_password::get).post(routes::auth::reset_password::post),
        )
        // RGPD self-service (front epic F10): the account hub, the export
        // download, and the grace-period deletion flow. The three public legal
        // documents need no session — they must be readable before registering,
        // and the CGU are what registering accepts (linked from the login and
        // register footers).
        .route("/privacy-policy", get(routes::privacy::get))
        .route("/legal-notice", get(routes::legal::legal_notice))
        .route("/terms-of-service", get(routes::legal::terms_of_service))
        .route(
            routes::legal::ANNOUNCED_TERMS_PAGE,
            get(routes::legal::announced_terms_of_service),
        )
        .route("/account", get(routes::account::get))
        // The profile photo (#468). The upload streams the body to apps/api
        // without holding it, so it takes no `DefaultBodyLimit`: apps/api
        // bounds it (`routes::account::avatar::upload`).
        .route(
            "/account/avatar",
            get(routes::account::avatar::get).post(routes::account::avatar::upload),
        )
        .route(
            "/account/avatar/delete",
            post(routes::account::avatar::delete),
        )
        // The theme (#585): a cookie of this browser's, no API call.
        .route(
            routes::account::appearance::PATH,
            get(routes::account::appearance::get).post(routes::account::appearance::post),
        )
        // #819: the member's allergies and dislikes. Every change posts,
        // the food in the body.
        .route(
            routes::account::allergies::PATH,
            get(routes::account::allergies::get),
        )
        .route(
            "/account/allergies/consent",
            post(routes::account::allergies::consent),
        )
        .route(
            "/account/allergies/add",
            post(routes::account::allergies::add),
        )
        .route(
            "/account/allergies/remove",
            post(routes::account::allergies::remove),
        )
        .route(
            "/account/allergies/sharing",
            post(routes::account::allergies::sharing),
        )
        .route(
            "/account/allergies/search",
            post(routes::account::allergies::search),
        )
        .route(
            "/account/allergies/clear",
            get(routes::account::allergies::clear_page).post(routes::account::allergies::clear),
        )
        .route("/account/export", get(routes::account::export::get))
        .route(
            "/account/export/download",
            get(routes::account::export::download),
        )
        .route(
            "/account/delete",
            get(routes::account::delete::get).post(routes::account::delete::post),
        )
        .route(
            "/account/delete/cancel",
            post(routes::account::delete::cancel),
        )
        // Reminder channel and this device's notifications (#306), and
        // the service worker, at the root so its scope is the whole site.
        .route(
            "/account/notifications",
            get(routes::account::notifications::get).post(routes::account::notifications::post),
        )
        .route(
            "/account/notifications/subscription",
            post(routes::account::notifications::subscription),
        )
        .route(
            "/account/notifications/devices/remove",
            post(routes::account::notifications::remove_devices),
        )
        // The next reminders the Android app schedules on the phone (#668).
        .route(
            "/account/notifications/upcoming",
            get(routes::account::notifications::upcoming),
        )
        // The app's push token (#1004), registered on each page and
        // forgotten at logout by the same script.
        .route(
            "/account/notifications/fcm-token",
            post(routes::account::notifications::fcm_token)
                .delete(routes::account::notifications::fcm_token),
        )
        // What the service worker asks on each push (#536). A `POST`: the
        // answer takes the push off the device's count (#783).
        .route(
            "/account/notifications/last-push",
            post(routes::account::notifications::last_push),
        )
        // The member's live sessions (#225).
        .route("/account/sessions", get(routes::account::sessions::get))
        .route(
            "/account/sessions/revoke-all",
            post(routes::account::sessions::revoke_all),
        )
        .route(
            "/sw.js",
            get(routes::account::notifications::service_worker),
        )
        // The one page the session of an account without age declaration
        // opens (#318).
        .route(
            "/account/age",
            get(routes::account::age::get).post(routes::account::age::post),
        )
        // The one page the session of an account without acceptance of the
        // CGU opens (#319); its POST also takes a member's acknowledgement
        // of a new version.
        .route(
            "/account/terms",
            get(routes::account::terms::get).post(routes::account::terms::post),
        )
        // The one page a restricted session opens (#289).
        .route(
            "/account/deactivated",
            get(routes::account::deactivated::get),
        )
        .route(
            "/account/deactivated/reactivation-request",
            post(routes::account::deactivated::request),
        )
        .route("/agenda", get(routes::agenda::calendar::get))
        .route(
            "/agenda/new",
            // The sheet can carry a file (#525): its multipart body gets the
            // upload page's limit, a plain form post keeps axum's 2 MiB
            // (`routes::agenda::new::post`).
            get(routes::agenda::new::get)
                .post(routes::agenda::new::post)
                .layer(axum::extract::DefaultBodyLimit::max(
                    manage_our_home_http_guard::MAX_UPLOAD_BODY_BYTES,
                )),
        )
        .route(
            "/agenda/choisir",
            // Choosing a day and an hour from an event's form (#795). The
            // sheet sent there without JavaScript still carries its file:
            // the route takes the sheet's limit, and drops the file as it
            // reads it (`routes::agenda::pick::post`).
            get(routes::agenda::pick::get)
                .post(routes::agenda::pick::post)
                .layer(axum::extract::DefaultBodyLimit::max(
                    manage_our_home_http_guard::MAX_UPLOAD_BODY_BYTES,
                )),
        )
        // Google Calendar import (front epic F11): registered before the
        // `/agenda/{id}` family below purely for readability — the router
        // matches the static `imports` segment ahead of the `{id}` param
        // regardless of declaration order.
        .route(
            "/agenda/imports",
            get(routes::agenda::imports::get).post(routes::agenda::imports::create),
        )
        .route("/agenda/imports/new", get(routes::agenda::imports::new_get))
        .route(
            "/agenda/imports/{id}/import",
            post(routes::agenda::imports::run),
        )
        .route(
            "/agenda/imports/{id}/delete",
            get(routes::agenda::imports::delete_get).post(routes::agenda::imports::delete_post),
        )
        .route("/agenda/{id}", get(routes::agenda::detail::get))
        .route(
            "/agenda/{id}/edit",
            get(routes::agenda::edit::get).post(routes::agenda::edit::post),
        )
        .route(
            "/agenda/{id}/delete",
            get(routes::agenda::detail::delete_confirm).post(routes::agenda::detail::delete),
        )
        .route(
            "/agenda/{id}/complete",
            post(routes::agenda::detail::complete),
        )
        .route(
            "/agenda/{id}/reminders",
            post(routes::agenda::reminders::add),
        )
        .route(
            "/agenda/{id}/reminders/{rid}/delete",
            post(routes::agenda::reminders::delete),
        )
        .route(
            "/agenda/{id}/attachments",
            // The page reads the whole file before relaying it: without a
            // limit of its own it had axum's 2 MiB default, where apps/api
            // and Caddy take 20 MiB plus framing (#243).
            post(routes::agenda::attachments::upload).layer(axum::extract::DefaultBodyLimit::max(
                manage_our_home_http_guard::MAX_UPLOAD_BODY_BYTES,
            )),
        )
        .route(
            "/agenda/{id}/attachments/{aid}/file",
            get(routes::agenda::attachments::file),
        )
        .route(
            "/agenda/{id}/attachments/{aid}/thumb",
            get(routes::agenda::attachments::thumb),
        )
        .route(
            "/agenda/{id}/attachments/{aid}/delete",
            post(routes::agenda::attachments::delete),
        )
        .route("/stocks", get(routes::stocks::list::get))
        .route(
            "/stocks/new",
            get(routes::stocks::new::get).post(routes::stocks::new::post),
        )
        // The barcode lookup: a POST, since apps/api's writes (#782).
        .route("/stocks/new/scan", post(routes::stocks::new::scan))
        .route(
            "/stocks/new/photo",
            // The photo is read whole: axum's 2 MiB default would refuse
            // most phone pictures (#402).
            post(routes::stocks::new::photo).layer(axum::extract::DefaultBodyLimit::max(
                routes::stocks::photo::MAX_PHOTO_BODY_BYTES,
            )),
        )
        .route(
            "/stocks/receipt",
            // A till receipt is read whole before it is sent on, up to the
            // attachments' cap (#1043): the upload page's limit.
            get(routes::stocks::receipt::get)
                .post(routes::stocks::receipt::post)
                .layer(axum::extract::DefaultBodyLimit::max(
                    manage_our_home_http_guard::MAX_UPLOAD_BODY_BYTES,
                )),
        )
        // The article's type, searched as one types (#1135): a POST, so
        // that the term stays out of the address.
        .route(
            "/stocks/types",
            post(routes::stocks::item_type::search_types),
        )
        // The type proposed once an article's name is typed (#1138).
        .route(
            "/stocks/types/proposal",
            post(routes::stocks::item_type::propose_type),
        )
        // The review of a ticket read, imported (#1044).
        .route(
            "/stocks/receipt/{receipt_id}/import",
            post(routes::stocks::review::import),
        )
        .route("/stocks/{id}", get(routes::stocks::detail::get))
        .route(
            "/stocks/{id}/edit",
            get(routes::stocks::edit::get).post(routes::stocks::edit::post),
        )
        .route("/stocks/{id}/adjust", post(routes::stocks::detail::adjust))
        .route("/stocks/{id}/delete", post(routes::stocks::detail::delete))
        .route(
            "/stocks/{id}/ingredient",
            post(routes::stocks::detail::link),
        )
        .route(
            "/stocks/{id}/ingredient/delete",
            post(routes::stocks::detail::unlink),
        )
        .route("/recipes", get(routes::recipes::list::get))
        .route("/recipes/week", get(routes::recipes::week::get))
        .route(
            "/recipes/depart",
            get(routes::recipes::start::get).post(routes::recipes::start::post),
        )
        .route(
            "/recipes/new",
            get(routes::recipes::new::get).post(routes::recipes::new::post),
        )
        .route(
            "/recipes/import",
            get(routes::recipes::import::get).post(routes::recipes::import::post),
        )
        .route("/recipes/library", get(routes::recipes::library::list))
        // Static, so it wins over `{id}` below (#911).
        .route("/recipes/library/mine", get(routes::recipes::mine::get))
        .route(
            "/recipes/library/{id}",
            get(routes::recipes::library::detail),
        )
        .route(
            "/recipes/library/{id}/add",
            post(routes::recipes::library::add),
        )
        .route(
            "/recipes/library/{id}/report",
            get(routes::recipes::report::get).post(routes::recipes::report::post),
        )
        .route(
            "/recipes/library/{id}/withdraw",
            post(routes::recipes::mine::withdraw),
        )
        .route("/recipes/{id}", get(routes::recipes::detail::get))
        .route("/recipes/{id}/cook", get(routes::recipes::cook::get))
        .route(
            "/recipes/{id}/publish",
            get(routes::recipes::publish::get).post(routes::recipes::publish::post),
        )
        .route(
            "/recipes/{id}/unpublish",
            post(routes::recipes::publish::unpublish),
        )
        .route(
            "/recipes/{id}/edit",
            get(routes::recipes::edit::get).post(routes::recipes::edit::post),
        )
        .route("/recipes/{id}/select", post(routes::recipes::select))
        .route("/recipes/{id}/deselect", post(routes::recipes::deselect))
        .route("/recipes/{id}/planning", post(routes::recipes::plan))
        .route(
            "/recipes/{id}/replace",
            get(routes::recipes::replace::get).post(routes::recipes::replace::post),
        )
        .route(
            "/recipes/{id}/planning/clear",
            post(routes::recipes::clear_plan),
        )
        .route(
            "/recipes/{id}/missing",
            get(routes::recipes::missing::get).post(routes::recipes::missing::post),
        )
        .route(
            "/recipes/{id}/done",
            get(routes::recipes::outcome::done_get).post(routes::recipes::outcome::done_post),
        )
        .route(
            "/recipes/{id}/abandon",
            get(routes::recipes::outcome::abandon_get).post(routes::recipes::outcome::abandon_post),
        )
        .route(
            "/recipes/{id}/delete",
            post(routes::recipes::detail::delete),
        )
        .route("/grocery-list", get(routes::grocery_list::list::get))
        .route("/grocery-list/add", post(routes::grocery_list::list::add))
        .route(
            "/grocery-list/generate",
            post(routes::grocery_list::list::generate),
        )
        .route(
            "/grocery-list/reception",
            get(routes::grocery_list::reception::get).post(routes::grocery_list::reception::post),
        )
        .route("/grocery-list/{id}", get(routes::grocery_list::edit::get))
        .route(
            "/grocery-list/{id}/check",
            post(routes::grocery_list::list::check),
        )
        .route(
            "/grocery-list/{id}/edit",
            post(routes::grocery_list::edit::post),
        )
        .route(
            "/grocery-list/{id}/delete",
            post(routes::grocery_list::edit::delete),
        )
        .route(
            "/grocery-list/{id}/price",
            post(routes::grocery_list::list::price),
        )
        .route("/budget", get(routes::budget::list::get))
        .route(
            "/budget/new",
            get(routes::budget::new::get).post(routes::budget::new::post),
        )
        .route("/budget/settings", get(routes::budget::settings::get))
        .route("/budget/settings/cap", post(routes::budget::settings::cap))
        .route(
            "/budget/settings/alerts",
            post(routes::budget::settings::alerts),
        )
        .route(
            "/budget/settings/categories",
            post(routes::budget::settings::create_category),
        )
        .route(
            "/budget/settings/categories/{id}",
            post(routes::budget::settings::update_category),
        )
        .route(
            "/budget/settings/categories/{id}/delete",
            post(routes::budget::settings::delete_category),
        )
        .route("/budget/{id}", get(routes::budget::edit::get))
        .route("/budget/{id}/edit", post(routes::budget::edit::post))
        .route("/budget/{id}/delete", post(routes::budget::edit::delete))
        .route("/budget/{id}/receipt", get(routes::budget::receipt::file))
        .route(
            "/messagerie",
            get(routes::messagerie::thread::get).post(routes::messagerie::thread::post),
        )
        .route(
            "/messagerie/read",
            post(routes::messagerie::thread::mark_read),
        )
        .route(
            "/messagerie/{id}/edit",
            post(routes::messagerie::thread::edit),
        )
        .route(
            "/messagerie/{id}/delete",
            post(routes::messagerie::thread::delete),
        )
        .route("/notifications", get(routes::notifications::get))
        .route(
            "/notifications/read",
            post(routes::notifications::mark_all_read),
        )
        .route(
            "/notifications/{id}/open",
            post(routes::notifications::open),
        )
        // A click on a push (#862), from the service worker.
        .route(
            "/notifications/pushed/read",
            post(routes::notifications::mark_pushed_read),
        )
        .route("/admin/groups", get(routes::admin::groups::get))
        .route("/admin/groups/{id}", get(routes::admin::groups::detail))
        .route(
            "/admin/groups/{id}/owner",
            post(routes::admin::groups::designate_owner),
        )
        .route("/admin/users", get(routes::admin::users::get))
        .route("/admin/users/{id}", get(routes::admin::users::detail))
        .route(
            "/admin/users/{id}/deactivate",
            post(routes::admin::users::deactivate),
        )
        .route(
            "/admin/users/{id}/reactivate",
            post(routes::admin::users::reactivate),
        )
        .route(
            "/admin/users/{id}/reactivation-request/refuse",
            post(routes::admin::users::refuse_reactivation),
        )
        .route("/groups", get(routes::groups::list::get))
        .route("/groups/join", post(routes::groups::list::join))
        .route("/groups/switch", post(routes::groups::switch))
        .route(
            "/groups/{id}/ownership-notice",
            post(routes::groups::ownership::acknowledge),
        )
        .route(
            "/groups/new",
            get(routes::groups::new::get).post(routes::groups::new::post),
        )
        .route(
            "/groups/invitations/{token}/accept",
            get(routes::groups::invitations::get).post(routes::groups::invitations::post),
        )
        .route(
            "/groups/{id}/allergies",
            get(routes::groups::allergies::get).post(routes::groups::allergies::post),
        )
        .route("/groups/{id}/members", get(routes::groups::members::get))
        .route(
            "/groups/{id}/members/invite",
            post(routes::groups::members::invite),
        )
        .route(
            "/groups/{id}/members/{user_id}",
            get(routes::groups::profile::get),
        )
        // A member's photo (#468), under the rule of their profile.
        .route(
            "/groups/{id}/members/{user_id}/avatar",
            get(routes::groups::avatar::get),
        )
        .route(
            "/groups/{id}/members/{user_id}/role",
            post(routes::groups::members::change_role),
        )
        .route(
            "/groups/{id}/members/{user_id}/remove",
            post(routes::groups::members::remove),
        )
        .route("/groups/{id}/settings", get(routes::groups::settings::get))
        .route(
            "/groups/{id}/settings/rename",
            post(routes::groups::settings::rename),
        )
        .route(
            "/groups/{id}/settings/accent",
            post(routes::groups::settings::accent),
        )
        .route(
            "/groups/{id}/settings/calendar",
            post(routes::groups::settings::calendar),
        )
        .route(
            "/groups/{id}/settings/equipment",
            post(routes::groups::settings::equipment),
        )
        .route(
            "/groups/{id}/settings/access",
            post(routes::groups::settings::access),
        )
        .route(
            "/groups/{id}/settings/transfer",
            post(routes::groups::settings::transfer),
        )
        .route(
            "/groups/{id}/settings/leave",
            post(routes::groups::settings::leave),
        )
        .route(
            "/groups/{id}/settings/delete",
            post(routes::groups::settings::delete),
        )
        // Every route (#219): a form can be dripped as slowly as an upload.
        // It sits outside the routes so no handler sees an unguarded body.
        .layer(axum::middleware::from_fn_with_state(
            body_guard,
            manage_our_home_http_guard::guard_request_body,
        ))
        // Outermost, so a forged request is refused before its body is read.
        .layer(axum::middleware::from_fn_with_state(
            origin_guard,
            manage_our_home_http_guard::guard_cross_origin,
        ))
        // The theme the visitor chose (#585), around everything above so
        // that every page — the guards' refusals included — is written in
        // it: `app::document` reads it back.
        .layer(axum::middleware::from_fn(theme::scope))
        // The slot the active family's accent (#538) is recorded into by
        // the shared header, and read back by `app::document`.
        .layer(axum::middleware::from_fn(family::accent_scope))
        // Whether the request is the Android app's (#668), read back by
        // `app::document` and `/account/notifications`.
        .layer(axum::middleware::from_fn(mobile_app::scope))
        // The orchestrator's probes (#424), after every layer so that none
        // applies: they read no cookie and no body.
        .route("/healthz", get(routes::health::healthz))
        .route("/readyz", get(routes::health::readyz))
        .with_state(state)
}

/// The cross-origin guard on the real router (#223). The decision itself
/// is covered by `manage_our_home_http_guard::origin`'s own tests; these
/// check that every form post goes through it, `/login` first, and that
/// a refused one never reaches apps/api.
#[cfg(test)]
mod cross_origin_tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use axum::body::Body;
    use axum::http::{header, Method, Request, StatusCode};
    use axum::routing::{get, post};
    use axum::Router;
    use tower::ServiceExt;

    use super::*;

    /// An apps/api that has no session to report and accepts every login,
    /// counting them.
    async fn fake_api(logins: Arc<AtomicUsize>) -> String {
        let app = Router::new()
            .route("/auth/me", get(|| async { StatusCode::UNAUTHORIZED }))
            .route(
                "/auth/login",
                post(move || async move {
                    logins.fetch_add(1, Ordering::SeqCst);
                    (
                        [(header::SET_COOKIE, "session=attacker; Path=/; HttpOnly")],
                        axum::Json(serde_json::json!({})),
                    )
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{addr}")
    }

    async fn web() -> (Router, Arc<AtomicUsize>) {
        let logins = Arc::new(AtomicUsize::new(0));
        let api = fake_api(logins.clone()).await;
        let router = build_router(AppState {
            http: reqwest::Client::new(),
            api_internal_base_url: api,
            api_public_base_url: "/api".into(),
            body_read_limits: manage_our_home_http_guard::BodyReadLimits::PRODUCTION,
            upload_gate: manage_our_home_http_guard::UploadGate::production(),
            shutdown: manage_our_home_http_guard::Shutdown::new(),
        });
        (router, logins)
    }

    fn login(headers: &[(&str, &str)]) -> Request<Body> {
        let mut builder = Request::builder()
            .method(Method::POST)
            .uri("/login")
            .header(header::HOST, "maison.test")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        for (k, v) in headers {
            builder = builder.header(*k, *v);
        }
        builder
            .body(Body::from(
                "email=attacker%40evil.test&password=attacker-password",
            ))
            .unwrap()
    }

    #[tokio::test]
    async fn a_cross_site_login_is_refused_before_apps_api() {
        let (router, logins) = web().await;
        for headers in [
            &[
                ("sec-fetch-site", "cross-site"),
                ("origin", "https://evil.test"),
            ][..],
            // A sibling subdomain: same site, another origin.
            &[
                ("sec-fetch-site", "same-site"),
                ("origin", "https://other.maison.test"),
            ][..],
            // A browser without Fetch Metadata.
            &[("origin", "https://evil.test")][..],
        ] {
            let resp = router.clone().oneshot(login(headers)).await.unwrap();
            assert_eq!(resp.status(), StatusCode::FORBIDDEN, "{headers:?}");
            assert!(resp.headers().get(header::SET_COOKIE).is_none());
        }
        assert_eq!(logins.load(Ordering::SeqCst), 0, "apps/api was reached");
    }

    #[tokio::test]
    async fn a_same_origin_login_goes_through() {
        let (router, logins) = web().await;
        for headers in [
            &[
                ("sec-fetch-site", "same-origin"),
                ("origin", "https://maison.test"),
            ][..],
            &[("origin", "https://maison.test")][..],
            // Not a browser.
            &[][..],
        ] {
            let resp = router.clone().oneshot(login(headers)).await.unwrap();
            assert_eq!(resp.status(), StatusCode::SEE_OTHER, "{headers:?}");
            assert!(resp.headers().get(header::SET_COOKIE).is_some());
        }
        assert_eq!(logins.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn a_cross_site_register_is_refused() {
        let (router, _) = web().await;
        let request = Request::builder()
            .method(Method::POST)
            .uri("/register")
            .header("sec-fetch-site", "cross-site")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("email=a%40b.test"))
            .unwrap();
        let resp = router.oneshot(request).await.unwrap();
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn a_cross_site_get_still_renders() {
        // A link from another site to the login page is a navigation.
        let (router, _) = web().await;
        let request = Request::builder()
            .uri("/login")
            .header("sec-fetch-site", "cross-site")
            .body(Body::empty())
            .unwrap();
        let resp = router.oneshot(request).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
    }
}

/// The theme on the real router (#585): the middleware reads the cookie for
/// every page, and a cookie it does not know never fails one.
#[cfg(test)]
mod theme_tests {
    use axum::body::Body;
    use axum::http::{header, Request, StatusCode};
    use axum::routing::get;
    use axum::Router;
    use tower::ServiceExt;

    use super::*;

    /// An apps/api with no session to report: `/login` renders.
    async fn web() -> Router {
        let app = Router::new().route("/auth/me", get(|| async { StatusCode::UNAUTHORIZED }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        build_router(AppState {
            http: reqwest::Client::new(),
            api_internal_base_url: format!("http://{addr}"),
            api_public_base_url: "/api".into(),
            body_read_limits: manage_our_home_http_guard::BodyReadLimits::PRODUCTION,
            upload_gate: manage_our_home_http_guard::UploadGate::production(),
            shutdown: manage_our_home_http_guard::Shutdown::new(),
        })
    }

    /// The status and the `<html>` tag of `/login` under these cookies.
    async fn html_tag(cookies: &[&str]) -> (StatusCode, String) {
        let mut request = Request::builder().uri("/login");
        for cookie in cookies {
            request = request.header(header::COOKIE, *cookie);
        }
        let response = web()
            .await
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let body = String::from_utf8(body.to_vec()).unwrap();
        let at = body.find("<html").expect("an <html> tag");
        let tag = body[at..at + body[at..].find('>').unwrap() + 1].to_string();
        (status, tag)
    }

    #[tokio::test]
    async fn a_forced_theme_is_written_on_html() {
        assert_eq!(
            html_tag(&["__Host-theme=dark"]).await,
            (
                StatusCode::OK,
                r#"<html lang="fr" data-theme="dark">"#.into()
            )
        );
        assert_eq!(
            html_tag(&["session=x; __Host-theme=light"]).await,
            (
                StatusCode::OK,
                r#"<html lang="fr" data-theme="light">"#.into()
            )
        );
    }

    /// HTTP/2 may send the cookies in several headers.
    #[tokio::test]
    async fn the_cookie_is_found_in_any_cookie_header() {
        assert_eq!(
            html_tag(&["session=x", "__Host-theme=dark"]).await,
            (
                StatusCode::OK,
                r#"<html lang="fr" data-theme="dark">"#.into()
            )
        );
    }

    #[tokio::test]
    async fn without_a_known_choice_the_page_follows_the_device() {
        for cookies in [
            &[][..],
            &["__Host-theme=purple"],
            &["theme=dark"],
            &["__Host-theme="],
        ] {
            assert_eq!(
                html_tag(cookies).await,
                (StatusCode::OK, r#"<html lang="fr">"#.into()),
                "{cookies:?}"
            );
        }
    }
}

/// The active family's colour on the real router (#538): the shared header
/// records it, `app::document` writes it on `<html>`.
#[cfg(test)]
mod accent_tests {
    use axum::body::Body;
    use axum::http::{header, Request, StatusCode};
    use axum::routing::get;
    use axum::Router;
    use tower::ServiceExt;

    use super::*;

    const OCEAN: &str = "00000000-0000-0000-0000-00000000000a";
    const SARCELLE: &str = "00000000-0000-0000-0000-00000000000b";

    /// An apps/api with a session and two families, Océan then Sarcelle.
    async fn web() -> Router {
        let app = Router::new()
            .route(
                "/auth/me",
                get(|| async {
                    axum::Json(serde_json::json!({
                        "user_id": "00000000-0000-0000-0000-000000000001",
                        "email": "a@example.test",
                        "display_name": "A",
                        "email_verified": true,
                        "terms_accepted_version": "2026-01-01",
                    }))
                }),
            )
            .route(
                "/groups",
                get(|| async {
                    axum::Json(serde_json::json!([
                        { "group_id": OCEAN, "name": "Bleus", "role": "admin", "accent": "ocean" },
                        { "group_id": SARCELLE, "name": "Verts", "role": "owner", "accent": "sarcelle" },
                    ]))
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        build_router(AppState {
            http: reqwest::Client::new(),
            api_internal_base_url: format!("http://{addr}"),
            api_public_base_url: "/api".into(),
            body_read_limits: manage_our_home_http_guard::BodyReadLimits::PRODUCTION,
            upload_gate: manage_our_home_http_guard::UploadGate::production(),
            shutdown: manage_our_home_http_guard::Shutdown::new(),
        })
    }

    async fn html_tag(path: &str, cookie: &str) -> (StatusCode, String) {
        let request = Request::builder()
            .uri(path)
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .unwrap();
        let response = web().await.oneshot(request).await.unwrap();
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let body = String::from_utf8(body.to_vec()).unwrap();
        let at = body.find("<html").expect("an <html> tag");
        (
            status,
            body[at..at + body[at..].find('>').unwrap() + 1].to_string(),
        )
    }

    #[tokio::test]
    async fn a_page_wears_its_active_familys_accent() {
        for (cookie, tag) in [
            (
                format!("session=x; active_group_id={OCEAN}"),
                r#"<html lang="fr" data-accent="ocean">"#,
            ),
            (
                format!("session=x; active_group_id={SARCELLE}"),
                r#"<html lang="fr" data-accent="sarcelle">"#,
            ),
            // No preference: the first family.
            (
                "session=x".to_string(),
                r#"<html lang="fr" data-accent="ocean">"#,
            ),
            // With a forced theme, both attributes.
            (
                format!("session=x; __Host-theme=dark; active_group_id={SARCELLE}"),
                r#"<html lang="fr" data-theme="dark" data-accent="sarcelle">"#,
            ),
        ] {
            assert_eq!(
                html_tag("/groups", &cookie).await,
                (StatusCode::OK, tag.to_string()),
                "{cookie}"
            );
        }
    }
}

/// `POST /login` hands apps/api the client address it saw (#178), read from
/// the connection's `ConnectInfo` — an `Extension` since axum 0.8, which has
/// no optional form of that extractor (#625). Served the way
/// `shutdown::serve` serves it, the peer closes the forwarded chain; served
/// without connect info, nothing is forwarded at all.
#[cfg(test)]
mod login_peer_tests {
    use std::net::SocketAddr;
    use std::sync::{Arc, Mutex};

    use axum::http::{HeaderMap, StatusCode};
    use axum::routing::{get, post};
    use axum::Router;

    use super::*;

    /// An apps/api that accepts every login and records the forwarded
    /// chain each one carried.
    async fn fake_api(seen: Arc<Mutex<Vec<Option<String>>>>) -> String {
        let app = Router::new()
            .route("/auth/me", get(|| async { StatusCode::UNAUTHORIZED }))
            .route(
                "/auth/login",
                post(move |headers: HeaderMap| async move {
                    seen.lock().unwrap().push(
                        headers
                            .get(client_ip::FORWARDED_FOR)
                            .map(|v| v.to_str().unwrap().to_string()),
                    );
                    axum::Json(serde_json::json!({}))
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{addr}")
    }

    fn state(api: String) -> AppState {
        AppState {
            http: reqwest::Client::new(),
            api_internal_base_url: api,
            api_public_base_url: "/api".into(),
            body_read_limits: manage_our_home_http_guard::BodyReadLimits::PRODUCTION,
            upload_gate: manage_our_home_http_guard::UploadGate::production(),
            shutdown: manage_our_home_http_guard::Shutdown::new(),
        }
    }

    async fn login(web: &str, forwarded: Option<&str>) {
        let mut request = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap()
            .post(format!("{web}/login"))
            .header("content-type", "application/x-www-form-urlencoded")
            .body("email=a%40b.test&password=pw");
        if let Some(chain) = forwarded {
            request = request.header(client_ip::FORWARDED_FOR, chain);
        }
        assert_eq!(
            request.send().await.unwrap().status(),
            StatusCode::SEE_OTHER
        );
    }

    #[tokio::test]
    async fn the_peer_closes_the_forwarded_chain() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let app = build_router(state(fake_api(seen.clone()).await));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let web = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
            .unwrap()
        });
        login(&web, None).await;
        login(&web, Some("203.0.113.9")).await;
        assert_eq!(
            *seen.lock().unwrap(),
            [
                Some("127.0.0.1".to_string()),
                Some("203.0.113.9, 127.0.0.1".to_string()),
            ]
        );
    }

    #[tokio::test]
    async fn nothing_is_forwarded_without_connect_info() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let app = build_router(state(fake_api(seen.clone()).await));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let web = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        login(&web, Some("203.0.113.9")).await;
        assert_eq!(*seen.lock().unwrap(), [None]);
    }
}

/// The local reminders (#668) on the real router: `mobile_app::scope`
/// tells `app::document` which pages are the app's, and the relay the
/// script calls is routed to apps/api.
#[cfg(test)]
mod local_reminders_tests {
    use axum::body::Body;
    use axum::http::{header, Request, StatusCode};
    use axum::routing::get;
    use axum::Router;
    use tower::ServiceExt;

    use super::*;

    const REMINDER: &str = r#"[{
        "id": "00000000-0000-0000-0000-000000000001",
        "event_id": "00000000-0000-0000-0000-000000000002",
        "group_id": "00000000-0000-0000-0000-000000000003",
        "title": "Dentiste",
        "occurrence_at": "2026-11-10T13:30:00Z",
        "fire_at": "2026-11-10T13:00:00Z",
        "all_day": false
    }]"#;

    /// An apps/api with no session for `/auth/me` (`/login` renders), whose
    /// upcoming reminders answer `upcoming`.
    async fn web(upcoming: StatusCode) -> Router {
        let app = Router::new()
            .route("/auth/me", get(|| async { StatusCode::UNAUTHORIZED }))
            .route(
                "/account/reminders/upcoming",
                get(move || async move {
                    let list: serde_json::Value = serde_json::from_str(REMINDER).unwrap();
                    (upcoming, axum::Json(list))
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        build_router(AppState {
            http: reqwest::Client::new(),
            api_internal_base_url: format!("http://{addr}"),
            api_public_base_url: "/api".into(),
            body_read_limits: manage_our_home_http_guard::BodyReadLimits::PRODUCTION,
            upload_gate: manage_our_home_http_guard::UploadGate::production(),
            shutdown: manage_our_home_http_guard::Shutdown::new(),
        })
    }

    async fn get_as(router: Router, path: &str, user_agent: &str) -> (StatusCode, String) {
        let request = Request::builder()
            .uri(path)
            .header(header::USER_AGENT, user_agent)
            .header(header::COOKIE, "session=x")
            .body(Body::empty())
            .unwrap();
        let response = router.oneshot(request).await.unwrap();
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    /// The `<head>` of `/login` as served to `user_agent`.
    async fn head(user_agent: &str) -> String {
        let (status, body) = get_as(web(StatusCode::OK).await, "/login", user_agent).await;
        assert_eq!(status, StatusCode::OK);
        body[..body.find("</head>").expect("a </head>")].to_string()
    }

    const ANDROID_CHROME: &str = "Mozilla/5.0 (Linux; Android 14; Pixel 7) \
        AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Mobile Safari/537.36";

    #[tokio::test]
    async fn the_apps_pages_load_the_local_reminders_script() {
        let tag = assets::Script::LocalReminders.tag();
        let app = format!("{ANDROID_CHROME} {}", mobile_app::USER_AGENT_MARKER);
        assert!(head(&app).await.contains(&tag));
        assert!(!head(ANDROID_CHROME).await.contains(&tag));
    }

    #[tokio::test]
    async fn the_relay_answers_the_list_or_the_apis_401() {
        let (status, body) = get_as(
            web(StatusCode::OK).await,
            "/account/notifications/upcoming",
            ANDROID_CHROME,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&body).unwrap(),
            serde_json::from_str::<serde_json::Value>(REMINDER).unwrap()
        );
        let (status, _) = get_as(
            web(StatusCode::UNAUTHORIZED).await,
            "/account/notifications/upcoming",
            ANDROID_CHROME,
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
}

/// The relay of the Android app's push token (#1004) on the real router:
/// `apps/web/src/local-reminders.js` hands the token to
/// `/account/notifications/fcm-token`, which goes to apps/api's
/// `/account/fcm-tokens` with the member's session.
#[cfg(test)]
mod fcm_token_tests {
    use std::sync::{Arc, Mutex};

    use axum::body::Body;
    use axum::http::{header, HeaderMap, Method, Request, StatusCode};
    use axum::routing::post;
    use axum::Router;
    use tower::ServiceExt;

    use super::*;

    /// What the fake apps/api saw: method, cookie, body.
    type Seen = Arc<Mutex<Vec<(Method, Option<String>, serde_json::Value)>>>;

    /// An apps/api whose `/account/fcm-tokens` answers `registered` to a
    /// POST and `removed` to a DELETE, recording each call.
    async fn web(registered: StatusCode, removed: StatusCode) -> (Router, Seen) {
        let seen: Seen = Arc::default();
        let record = |seen: Seen, status: StatusCode| {
            move |method: Method, headers: HeaderMap, body: axum::Json<serde_json::Value>| {
                let seen = seen.clone();
                async move {
                    let cookie = headers
                        .get(header::COOKIE)
                        .and_then(|value| value.to_str().ok())
                        .map(str::to_owned);
                    seen.lock().unwrap().push((method, cookie, body.0));
                    status
                }
            }
        };
        let app = Router::new().route(
            "/account/fcm-tokens",
            post(record(seen.clone(), registered)).delete(record(seen.clone(), removed)),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let router = build_router(AppState {
            http: reqwest::Client::new(),
            api_internal_base_url: format!("http://{addr}"),
            api_public_base_url: "/api".into(),
            body_read_limits: manage_our_home_http_guard::BodyReadLimits::PRODUCTION,
            upload_gate: manage_our_home_http_guard::UploadGate::production(),
            shutdown: manage_our_home_http_guard::Shutdown::new(),
        });
        (router, seen)
    }

    async fn send(router: Router, method: Method, body: &str) -> StatusCode {
        let request = Request::builder()
            .method(method)
            .uri("/account/notifications/fcm-token")
            .header(header::COOKIE, "session=x")
            .header(header::CONTENT_TYPE, "application/json")
            .header("sec-fetch-site", "same-origin")
            .body(Body::from(body.to_owned()))
            .unwrap();
        router.oneshot(request).await.unwrap().status()
    }

    #[tokio::test]
    async fn the_token_goes_to_the_api_with_the_session() {
        let (router, seen) = web(StatusCode::CREATED, StatusCode::NO_CONTENT).await;
        let status = send(router, Method::POST, r#"{"token":"tok:en_1"}"#).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(
            *seen.lock().unwrap(),
            [(
                Method::POST,
                Some("session=x".to_owned()),
                serde_json::json!({ "token": "tok:en_1" })
            )]
        );
    }

    #[tokio::test]
    async fn the_logout_has_the_api_forget_the_token() {
        let (router, seen) = web(StatusCode::CREATED, StatusCode::NO_CONTENT).await;
        let status = send(router, Method::DELETE, r#"{"token":"tok:en_1"}"#).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(
            *seen.lock().unwrap(),
            [(
                Method::DELETE,
                Some("session=x".to_owned()),
                serde_json::json!({ "token": "tok:en_1" })
            )]
        );
    }

    #[tokio::test]
    async fn the_apis_refusals_come_back_as_they_are() {
        // No session, a token the API refuses, a server without FCM.
        for refused in [
            StatusCode::UNAUTHORIZED,
            StatusCode::BAD_REQUEST,
            StatusCode::CONFLICT,
        ] {
            let (router, _) = web(refused, refused).await;
            assert_eq!(
                send(router.clone(), Method::POST, r#"{"token":"t"}"#).await,
                refused
            );
            assert_eq!(
                send(router, Method::DELETE, r#"{"token":"t"}"#).await,
                refused
            );
        }
    }

    #[tokio::test]
    async fn what_is_not_a_token_never_reaches_the_api() {
        let (router, seen) = web(StatusCode::CREATED, StatusCode::NO_CONTENT).await;
        let status = send(router, Method::POST, r#"{"endpoint":"x"}"#).await;
        // The `Json` extractor's refusal, not a 404 from a missing route.
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(seen.lock().unwrap().is_empty());
    }
}
