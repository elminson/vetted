//! Responses with a success status other than 200, documented under that status.

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};

/// Answers with status `CODE` and the inner response, e.g. `Status<201, Json<Item>>`.
///
/// The spec lists the inner response's schema under `CODE` instead of 200. `CODE` must be
/// between 200 and 599: a 1xx would tell the client to switch protocols. Anything else fails
/// `cargo build` (`cargo check` doesn't evaluate the bound).
///
/// ```compile_fail
/// use axum::response::IntoResponse;
/// let _ = vetted::Status::<101, _>(vetted::Json(1)).into_response();
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct Status<const CODE: u16, T>(pub T);

/// `201 Created` with the inner response, like FastAPI's `status_code=201`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Created<T>(pub T);

/// `202 Accepted` with the inner response.
#[derive(Debug, Clone, Copy, Default)]
pub struct Accepted<T>(pub T);

/// `204 No Content`, with an empty body.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoContent;

impl<const CODE: u16, T: IntoResponse> IntoResponse for Status<CODE, T> {
    fn into_response(self) -> Response {
        const {
            assert!(
                CODE >= 200 && CODE < 600,
                "Status<CODE, _> needs a code from 200 to 599"
            )
        };
        let status = StatusCode::from_u16(CODE).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        (status, self.0).into_response()
    }
}

impl<T: IntoResponse> IntoResponse for Created<T> {
    fn into_response(self) -> Response {
        (StatusCode::CREATED, self.0).into_response()
    }
}

impl<T: IntoResponse> IntoResponse for Accepted<T> {
    fn into_response(self) -> Response {
        (StatusCode::ACCEPTED, self.0).into_response()
    }
}

impl IntoResponse for NoContent {
    fn into_response(self) -> Response {
        StatusCode::NO_CONTENT.into_response()
    }
}
