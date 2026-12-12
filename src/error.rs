//! FastAPI-compatible error bodies: `422 {"detail": [...]}` for bad input, `{"detail": "..."}` otherwise.

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use serde_json::{Value, json};

/// One segment of an error location, e.g. `["body", "items", 0, "name"]`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Loc {
    Key(String),
    Index(usize),
}

impl From<&str> for Loc {
    fn from(s: &str) -> Self {
        Loc::Key(s.to_owned())
    }
}

impl From<usize> for Loc {
    fn from(i: usize) -> Self {
        Loc::Index(i)
    }
}

/// A single validation failure, shaped like Pydantic's error entries.
#[derive(Debug, Clone, Serialize)]
pub struct ErrorItem {
    #[serde(rename = "type")]
    pub kind: String,
    pub loc: Vec<Loc>,
    pub msg: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<Value>,
}

/// Every input failure of one request, rendered as a 422 response.
#[derive(Debug, Clone, Default)]
pub struct RequestValidationError {
    pub errors: Vec<ErrorItem>,
}

impl RequestValidationError {
    /// Builds an error with a single entry.
    pub fn single(kind: &str, loc: Vec<Loc>, msg: impl Into<String>) -> Self {
        Self {
            errors: vec![ErrorItem {
                kind: kind.into(),
                loc,
                msg: msg.into(),
                input: None,
            }],
        }
    }

    /// A required field, parameter or header was absent.
    pub fn missing(loc: Vec<Loc>) -> Self {
        Self::single("missing", loc, "Field required")
    }

    /// Converts a garde report, prefixing each path with `root` (e.g. "body", "query").
    pub fn from_garde(root: &str, report: &garde::Report) -> Self {
        let errors = report
            .iter()
            .map(|(path, err)| {
                let mut loc = vec![Loc::from(root)];
                loc.extend(parse_path(&path.to_string()));
                ErrorItem {
                    kind: "value_error".into(),
                    loc,
                    msg: err.to_string(),
                    input: None,
                }
            })
            .collect();
        Self { errors }
    }

    /// Converts a deserialization error with its field path into one entry.
    pub fn from_serde<E: std::fmt::Display>(
        root: &str,
        err: &serde_path_to_error::Error<E>,
    ) -> Self {
        let mut loc = vec![Loc::from(root)];
        loc.extend(parse_path(&err.path().to_string()));
        let message = err.inner().to_string();
        match missing_field(&message) {
            Some(field) => {
                loc.push(Loc::Key(field));
                Self::missing(loc)
            }
            None => Self::single("value_error", loc, message),
        }
    }
}

impl IntoResponse for RequestValidationError {
    fn into_response(self) -> Response {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({ "detail": self.errors })),
        )
            .into_response()
    }
}

/// An error with a status and a `{"detail": ...}` body, like FastAPI's `HTTPException`.
#[derive(Debug, Clone)]
pub struct HttpError {
    pub status: StatusCode,
    pub detail: String,
}

impl HttpError {
    pub fn new(status: StatusCode, detail: impl Into<String>) -> Self {
        Self {
            status,
            detail: detail.into(),
        }
    }
}

impl IntoResponse for HttpError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({ "detail": self.detail }))).into_response()
    }
}

/// Splits `items[0].name` into `["items", 0, "name"]`; `.` alone means the root.
pub(crate) fn parse_path(path: &str) -> Vec<Loc> {
    let mut out = Vec::new();
    for part in path.split('.').filter(|p| !p.is_empty()) {
        let mut rest = part;
        if let Some(i) = rest.find('[') {
            out.push(Loc::Key(rest[..i].to_owned()));
            rest = &rest[i..];
            while let Some(end) = rest.find(']') {
                match rest[1..end].parse::<usize>() {
                    Ok(n) => out.push(Loc::Index(n)),
                    Err(_) => out.push(Loc::Key(rest[1..end].trim_matches('"').to_owned())),
                }
                rest = &rest[end + 1..];
            }
        } else {
            out.push(Loc::Key(rest.to_owned()));
        }
    }
    out
}

/// Extracts `name` from serde's "missing field `name`" message.
fn missing_field(message: &str) -> Option<String> {
    let rest = message.strip_prefix("missing field `")?;
    Some(rest[..rest.find('`')?].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_paths() {
        let loc = parse_path("items[2].name");
        assert_eq!(
            loc,
            vec![Loc::from("items"), Loc::Index(2), Loc::from("name")]
        );
        assert!(parse_path(".").is_empty());
    }

    #[test]
    fn reads_missing_field_name() {
        assert_eq!(
            missing_field("missing field `price` at line 1 column 9").as_deref(),
            Some("price")
        );
        assert_eq!(missing_field("invalid type"), None);
    }
}
