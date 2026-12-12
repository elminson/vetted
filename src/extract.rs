//! Extractors that parse and validate input, failing with a FastAPI-shaped 422.

use axum::{
    extract::{
        FromRequest, FromRequestParts, RawPathParams, Request, path::ErrorKind,
        rejection::PathRejection,
    },
    http::request::Parts,
    response::{IntoResponse, Response},
};
use bytes::Bytes;
use garde::Validate;
use schemars::JsonSchema;
use serde::{Serialize, de::DeserializeOwned};

use crate::{
    error::{Loc, RequestValidationError},
    missing::{deserialize_error, pairs_as_object},
};

/// JSON request body, deserialized then validated with garde. Also a JSON response.
#[derive(Debug, Clone, Copy, Default)]
pub struct Json<T>(pub T);

/// Query string, deserialized then validated with garde.
#[derive(Debug, Clone, Copy, Default)]
pub struct Query<T>(pub T);

/// URL-encoded form body (`application/x-www-form-urlencoded`), deserialized then validated with garde.
#[derive(Debug, Clone, Copy, Default)]
pub struct Form<T>(pub T);

/// Path parameters. A single value takes its name from the route template.
#[derive(Debug, Clone, Copy, Default)]
pub struct Path<T>(pub T);

fn validated<T>(root: &str, value: T) -> Result<T, RequestValidationError>
where
    T: Validate,
    T::Context: Default,
{
    value
        .validate()
        .map_err(|report| RequestValidationError::from_garde(root, &report))?;
    Ok(value)
}

impl<T, S> FromRequest<S> for Json<T>
where
    T: DeserializeOwned + Validate + JsonSchema,
    T::Context: Default,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let bytes = Bytes::from_request(req, state)
            .await
            .map_err(IntoResponse::into_response)?;
        if bytes.is_empty() {
            return Err(RequestValidationError::missing(vec![Loc::from("body")]).into_response());
        }
        let de = &mut serde_json::Deserializer::from_slice(&bytes);
        let value: T = serde_path_to_error::deserialize(de).map_err(|err| {
            if err.inner().is_syntax() || err.inner().is_eof() {
                let loc = vec![Loc::from("body"), Loc::Index(err.inner().column())];
                RequestValidationError::single("json_invalid", loc, "JSON decode error")
                    .into_response()
            } else {
                deserialize_error::<T, _>("body", &err, || serde_json::from_slice(&bytes).ok())
                    .into_response()
            }
        })?;
        validated("body", value)
            .map(Json)
            .map_err(IntoResponse::into_response)
    }
}

impl<T: Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> Response {
        axum::Json(self.0).into_response()
    }
}

impl<T, S> FromRequestParts<S> for Query<T>
where
    T: DeserializeOwned + Validate + JsonSchema,
    T::Context: Default,
    S: Send + Sync,
{
    type Rejection = RequestValidationError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let raw = parts.uri.query().unwrap_or_default();
        let de = serde_urlencoded::Deserializer::new(form_urlencoded::parse(raw.as_bytes()));
        let value: T = serde_path_to_error::deserialize(de).map_err(|err| {
            deserialize_error::<T, _>("query", &err, || Some(pairs_as_object(raw.as_bytes())))
        })?;
        validated("query", value).map(Query)
    }
}

impl<T, S> FromRequest<S> for Form<T>
where
    T: DeserializeOwned + Validate + JsonSchema,
    T::Context: Default,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let bytes = Bytes::from_request(req, state)
            .await
            .map_err(IntoResponse::into_response)?;
        let de = serde_urlencoded::Deserializer::new(form_urlencoded::parse(&bytes));
        let value: T = serde_path_to_error::deserialize(de).map_err(|err| {
            deserialize_error::<T, _>("body", &err, || Some(pairs_as_object(&bytes)))
                .into_response()
        })?;
        validated("body", value)
            .map(Form)
            .map_err(IntoResponse::into_response)
    }
}

impl<T, S> FromRequestParts<S> for Path<T>
where
    T: DeserializeOwned + Send,
    S: Send + Sync,
{
    type Rejection = RequestValidationError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let names: Vec<String> = match RawPathParams::from_request_parts(parts, state).await {
            Ok(params) => params.iter().map(|(k, _)| k.to_owned()).collect(),
            Err(_) => Vec::new(),
        };
        match axum::extract::Path::<T>::from_request_parts(parts, state).await {
            Ok(axum::extract::Path(value)) => Ok(Path(value)),
            Err(rejection) => Err(path_error(rejection, &names)),
        }
    }
}

/// Maps axum's path rejection to a 422 naming the parameter that failed.
fn path_error(rejection: PathRejection, names: &[String]) -> RequestValidationError {
    let PathRejection::FailedToDeserializePathParams(err) = rejection else {
        return RequestValidationError::single(
            "value_error",
            vec![Loc::from("path")],
            rejection.body_text(),
        );
    };
    let message = err.body_text();
    let name = match err.into_kind() {
        ErrorKind::ParseErrorAtKey { key, .. }
        | ErrorKind::DeserializeError { key, .. }
        | ErrorKind::InvalidUtf8InPathParam { key } => Some(key),
        ErrorKind::ParseErrorAtIndex { index, .. } => names.get(index).cloned(),
        _ => names.first().cloned().filter(|_| names.len() == 1),
    };
    let mut loc = vec![Loc::from("path")];
    loc.extend(name.map(Loc::Key));
    RequestValidationError::single("value_error", loc, message)
}
