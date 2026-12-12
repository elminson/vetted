//! Lists every required field a request left out, where serde stops at the first one.

use schemars::JsonSchema;
use serde_json::{Map, Value};

use crate::error::{Loc, RequestValidationError, parse_path};

/// Converts a deserialization error. When a field is missing, every required field absent
/// from the same object is reported, in declaration order, like FastAPI.
///
/// `input` gives the request data as JSON; it is only read on a missing-field error.
pub(crate) fn deserialize_error<T: JsonSchema, E: std::fmt::Display>(
    root: &str,
    err: &serde_path_to_error::Error<E>,
    input: impl FnOnce() -> Option<Value>,
) -> RequestValidationError {
    let mut error = RequestValidationError::from_serde(root, err);
    let [first] = error.errors.as_slice() else {
        return error;
    };
    let Some(Loc::Key(reported)) = first.loc.last().filter(|_| first.kind == "missing") else {
        return error;
    };
    let path = parse_path(&err.path().to_string());
    let Some(fields) = input().and_then(|input| absent_required::<T>(&input, &path)) else {
        return error;
    };
    if !fields.contains(reported) {
        return error;
    }
    let base = first.loc[..first.loc.len() - 1].to_vec();
    error.errors = fields
        .into_iter()
        .map(|field| {
            let mut loc = base.clone();
            loc.push(Loc::Key(field));
            RequestValidationError::missing(loc).errors.remove(0)
        })
        .collect();
    error
}

/// Required properties of `T`'s schema at `path` that the object at `path` in `input` lacks.
fn absent_required<T: JsonSchema>(input: &Value, path: &[Loc]) -> Option<Vec<String>> {
    let root = schemars::schema_for!(T).to_value();
    let defs = root.get("$defs").cloned().unwrap_or_default();
    let mut schema = resolve(&root, &defs)?;
    let mut value = input;
    for step in path {
        schema = match step {
            Loc::Key(key) => resolve(schema.get("properties")?.get(key)?, &defs)?,
            Loc::Index(_) => resolve(schema.get("items")?, &defs)?,
        };
        value = match step {
            Loc::Key(key) => value.get(key)?,
            Loc::Index(i) => value.get(i)?,
        };
    }
    let present = value.as_object()?;
    let required = schema.get("required")?.as_array()?;
    Some(
        required
            .iter()
            .filter_map(Value::as_str)
            .filter(|name| !present.contains_key(*name))
            .map(str::to_owned)
            .collect(),
    )
}

/// Follows `$ref`s and the non-null branch of an optional (`anyOf` with `null`).
fn resolve<'a>(schema: &'a Value, defs: &'a Value) -> Option<&'a Value> {
    if let Some(name) = schema.get("$ref").and_then(Value::as_str) {
        return resolve(defs.get(name.strip_prefix("#/$defs/")?)?, defs);
    }
    if let Some(branches) = schema.get("anyOf").and_then(Value::as_array) {
        let mut real = branches
            .iter()
            .filter(|b| b.get("type") != Some(&"null".into()));
        if let (Some(only), None) = (real.next(), real.next()) {
            return resolve(only, defs);
        }
    }
    Some(schema)
}

/// URL-encoded pairs as a JSON object; only the keys matter here.
pub(crate) fn pairs_as_object(raw: &[u8]) -> Value {
    let map: Map<String, Value> = form_urlencoded::parse(raw)
        .map(|(k, v)| (k.into_owned(), Value::String(v.into_owned())))
        .collect();
    Value::Object(map)
}
