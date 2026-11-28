use axum::extract::rejection::JsonRejection;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("not found")]
    NotFound,
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("conflict")]
    ConflictJson(serde_json::Value),
    #[error("unprocessable: {0}")]
    Unprocessable(String),
    #[error("unauthorized")]
    Unauthorized,
    #[error("forbidden")]
    Forbidden,
    /// A restricted session (#289) on a route only a full session opens:
    /// 403 `account_deactivated`. Only a caller who logged in with the
    /// account's credentials holds such a session.
    #[error("account deactivated")]
    AccountDeactivated,
    /// The full session of an account with no age declaration on file
    /// (#318) on a route that needs one: 403 `age_not_declared`. Only the
    /// declaration itself and logging out are open to it.
    #[error("age not declared")]
    AgeNotDeclared,
    /// The full session of an account with no acceptance of the CGU on file
    /// (#319) on a route that needs one: 403 `terms_not_accepted`. Only the
    /// acceptance itself and logging out are open to it.
    #[error("terms not accepted")]
    TermsNotAccepted,
    #[error("gone")]
    Gone,
    #[error("bad request: {0}")]
    BadRequest(String),
    /// Refused by a rate limit before doing the work — today only the
    /// per-(address, email) login lock of #178. Carries no detail on
    /// purpose: the same 429 answers a known email and an unknown one,
    /// because a lock whose shape depends on whether the account exists
    /// would reopen the enumeration oracle it was added to close.
    #[error("too many requests")]
    TooManyRequests,
    /// An upload turned away by `AppState::upload_gate` (#219): answered
    /// 503 with `Retry-After`, at once, without reading the body.
    #[error("uploads busy")]
    UploadsBusy,
    /// 413 with its code: an upload past its cap (#1040).
    #[error("payload too large: {0}")]
    PayloadTooLarge(&'static str),
    /// 503 with its code and, when it says one, a `Retry-After` in
    /// seconds: a resource of the process in use or missing (#1040).
    #[error("unavailable: {code}")]
    Unavailable {
        code: &'static str,
        retry_after_secs: Option<u64>,
    },
    /// A JSON body the extractor could not read, taken as a `Result` so the
    /// handler checks its access bar first (#532) and only then turns the
    /// body down — answered exactly as axum's own rejection would be.
    #[error(transparent)]
    Body(#[from] JsonRejection),
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        if let AppError::Body(rejection) = self {
            return rejection.into_response();
        }
        if let AppError::ConflictJson(body) = &self {
            return (StatusCode::CONFLICT, Json(body.clone())).into_response();
        }
        if let AppError::UploadsBusy = &self {
            return manage_our_home_http_guard::service_unavailable(
                Json(json!({ "error": "uploads_busy" })).into_response(),
            );
        }
        if let AppError::Unavailable {
            code,
            retry_after_secs,
        } = &self
        {
            let mut response = (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "error": code })),
            )
                .into_response();
            if let Some(secs) = retry_after_secs {
                response
                    .headers_mut()
                    .insert(axum::http::header::RETRY_AFTER, (*secs).into());
            }
            return response;
        }
        let (status, message) = match &self {
            AppError::NotFound => (StatusCode::NOT_FOUND, "not_found".to_string()),
            AppError::Conflict(m) => (StatusCode::CONFLICT, m.clone()),
            AppError::ConflictJson(_)
            | AppError::UploadsBusy
            | AppError::Unavailable { .. }
            | AppError::Body(_) => {
                unreachable!()
            }
            AppError::PayloadTooLarge(code) => (StatusCode::PAYLOAD_TOO_LARGE, code.to_string()),
            AppError::Unprocessable(m) => (StatusCode::UNPROCESSABLE_ENTITY, m.clone()),
            AppError::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized".to_string()),
            AppError::Forbidden => (StatusCode::FORBIDDEN, "forbidden".to_string()),
            AppError::AccountDeactivated => {
                (StatusCode::FORBIDDEN, "account_deactivated".to_string())
            }
            AppError::AgeNotDeclared => (StatusCode::FORBIDDEN, "age_not_declared".to_string()),
            AppError::TermsNotAccepted => (StatusCode::FORBIDDEN, "terms_not_accepted".to_string()),
            AppError::Gone => (StatusCode::GONE, "gone".to_string()),
            AppError::BadRequest(m) => (StatusCode::BAD_REQUEST, m.clone()),
            AppError::TooManyRequests => (
                StatusCode::TOO_MANY_REQUESTS,
                "too_many_attempts".to_string(),
            ),
            AppError::Internal(e) => {
                tracing::error!(error = ?e, "internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal_error".to_string(),
                )
            }
            AppError::Sqlx(e) => {
                tracing::error!(error = ?e, "database error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal_error".to_string(),
                )
            }
        };
        (status, Json(json!({ "error": message }))).into_response()
    }
}

pub type AppResult<T> = Result<T, AppError>;
