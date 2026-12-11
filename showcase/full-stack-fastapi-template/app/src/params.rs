//! Path parameters typed like the FastAPI signatures.

use axum::{
    Json as AxumJson,
    extract::{FromRequestParts, RawPathParams},
    http::{StatusCode, request::Parts},
    response::{IntoResponse, Response},
};
use serde_json::json;
use uuid::Uuid;
use vetted::{OperationCtx, OperationInput, Path};

/// A single `uuid.UUID` path parameter. Text pydantic cannot parse is a 422 `uuid_parsing`
/// error with pydantic's message, `input` and `ctx`.
pub struct PathUuid(pub Uuid);

impl<S: Send + Sync> FromRequestParts<S> for PathUuid {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Response> {
        let Path(raw) = Path::<String>::from_request_parts(parts, state)
            .await
            .map_err(IntoResponse::into_response)?;
        // pydantic-core parses `str` input with the `uuid` crate's `Uuid::parse_str`.
        let error = match Uuid::parse_str(&raw) {
            Ok(id) => return Ok(Self(id)),
            Err(err) => err.to_string(),
        };
        let name = RawPathParams::from_request_parts(parts, state)
            .await
            .ok()
            .and_then(|params| params.iter().next().map(|(key, _)| key.to_owned()))
            .unwrap_or_default();
        let detail = json!([{
            "type": "uuid_parsing",
            "loc": ["path", name],
            "msg": format!("Input should be a valid UUID, {error}"),
            "input": raw,
            "ctx": { "error": error },
        }]);
        Err((StatusCode::UNPROCESSABLE_ENTITY, AxumJson(json!({ "detail": detail }))).into_response())
    }
}

impl OperationInput for PathUuid {
    fn describe(ctx: &mut OperationCtx<'_>) {
        <Path<Uuid> as OperationInput>::describe(ctx);
    }
}
