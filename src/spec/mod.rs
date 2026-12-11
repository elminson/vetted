//! OpenAPI 3.1 description of handlers, built from the same types that parse the request.

mod document;
mod handler;

pub use document::SpecBuilder;
pub use handler::OperationHandler;

use std::collections::BTreeMap;

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::Response,
};
use schemars::{JsonSchema, SchemaGenerator};
use serde_json::{Value, json};

use crate::{
    error::HttpError,
    extract::{Form, Json, Path, Query},
    response::{Accepted, Created, NoContent, Status},
};

/// The operation being described, plus the schema generators shared by the whole API.
pub struct OperationCtx<'a> {
    pub(crate) input: &'a mut SchemaGenerator,
    pub(crate) output: &'a mut SchemaGenerator,
    pub(crate) path_names: Vec<String>,
    pub(crate) op: Operation,
}

/// One documented method on one path.
#[derive(Debug, Clone, Default)]
pub(crate) struct Operation {
    pub operation_id: String,
    pub summary: String,
    pub parameters: Vec<Value>,
    pub request_body: Option<Value>,
    pub responses: BTreeMap<String, Value>,
    pub validates: bool,
}

impl OperationCtx<'_> {
    /// Schema for a type read from the request (deserialize contract).
    pub fn input_schema<T: JsonSchema>(&mut self) -> Value {
        self.input.subschema_for::<T>().to_value()
    }

    /// Schema for a type written to the response (serialize contract).
    pub fn output_schema<T: JsonSchema>(&mut self) -> Value {
        self.output.subschema_for::<T>().to_value()
    }

    /// Adds a parameter; `location` is "path", "query", "header" or "cookie".
    pub fn param(&mut self, location: &str, name: &str, required: bool, schema: Value) {
        self.op
            .parameters
            .push(json!({ "name": name, "in": location, "required": required, "schema": schema }));
    }

    /// Documents that this operation can answer 422 with the standard error body.
    pub fn validates(&mut self) {
        self.op.validates = true;
    }

    /// Documents a response status, with an optional JSON body schema.
    pub fn response(&mut self, status: u16, description: &str, schema: Option<Value>) {
        let mut entry = json!({ "description": description });
        if let Some(schema) = schema {
            entry["content"] = json!({ "application/json": { "schema": schema } });
        }
        self.op.responses.insert(status.to_string(), entry);
    }

    /// Describes response `T`, then files the 200 entry it wrote under `status` instead.
    /// An entry already at 200 (e.g. from the `Ok` side of a `Result`) is kept.
    fn response_as<T: OperationOutput>(&mut self, status: &str, description: &str) {
        let earlier = self.op.responses.remove("200");
        T::describe(self);
        let mut entry = self.op.responses.remove("200").unwrap_or_else(|| json!({}));
        if let Some(earlier) = earlier {
            self.op.responses.insert("200".into(), earlier);
        }
        entry["description"] = description.into();
        self.op.responses.insert(status.into(), entry);
    }

    /// Adds every property of an object schema as a parameter in `location`.
    fn object_params<T: JsonSchema>(&mut self, location: &str) {
        let schema = T::json_schema(self.input).to_value();
        let required: Vec<&str> = schema["required"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let props = schema["properties"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        for (name, prop) in props {
            let is_required = required.contains(&name.as_str());
            self.param(location, &name, is_required, prop);
        }
    }
}

/// A handler argument that knows how to describe itself in the spec.
pub trait OperationInput {
    fn describe(_ctx: &mut OperationCtx<'_>) {}
}

/// A handler return type that knows which responses it produces.
pub trait OperationOutput {
    fn describe(_ctx: &mut OperationCtx<'_>) {}
}

impl<T: JsonSchema> OperationInput for Json<T> {
    fn describe(ctx: &mut OperationCtx<'_>) {
        let schema = ctx.input_schema::<T>();
        ctx.op.request_body = Some(
            json!({ "required": true, "content": { "application/json": { "schema": schema } } }),
        );
        ctx.validates();
    }
}

impl<T: JsonSchema> OperationInput for Form<T> {
    fn describe(ctx: &mut OperationCtx<'_>) {
        let schema = ctx.input_schema::<T>();
        ctx.op.request_body = Some(json!({
            "required": true,
            "content": { "application/x-www-form-urlencoded": { "schema": schema } }
        }));
        ctx.validates();
    }
}

impl<T: JsonSchema> OperationInput for Query<T> {
    fn describe(ctx: &mut OperationCtx<'_>) {
        ctx.object_params::<T>("query");
        ctx.validates();
    }
}

impl<T: JsonSchema> OperationInput for Path<T> {
    fn describe(ctx: &mut OperationCtx<'_>) {
        let schema = T::json_schema(ctx.input).to_value();
        if schema["type"] == "object" {
            ctx.object_params::<T>("path");
        } else {
            let names = ctx.path_names.clone();
            let items = schema["prefixItems"].as_array().cloned();
            for (i, name) in names.iter().enumerate() {
                let item = items
                    .as_ref()
                    .map_or_else(|| schema.clone(), |items| items[i].clone());
                ctx.param("path", name, true, item);
            }
        }
        ctx.validates();
    }
}

impl<S> OperationInput for State<S> {}
impl OperationInput for HeaderMap {}

impl<T: JsonSchema> OperationOutput for Json<T> {
    fn describe(ctx: &mut OperationCtx<'_>) {
        let schema = ctx.output_schema::<T>();
        ctx.response(200, "Successful Response", Some(schema));
    }
}

impl<T: OperationOutput, E: OperationOutput> OperationOutput for Result<T, E> {
    fn describe(ctx: &mut OperationCtx<'_>) {
        T::describe(ctx);
        E::describe(ctx);
    }
}

impl OperationOutput for HttpError {}

impl OperationOutput for Response {
    fn describe(ctx: &mut OperationCtx<'_>) {
        ctx.response(200, "Successful Response", None);
    }
}

impl OperationOutput for () {
    fn describe(ctx: &mut OperationCtx<'_>) {
        ctx.response(200, "Successful Response", None);
    }
}

impl<const CODE: u16, T: OperationOutput> OperationOutput for Status<CODE, T> {
    fn describe(ctx: &mut OperationCtx<'_>) {
        let description = if (200..300).contains(&CODE) {
            "Successful Response"
        } else {
            StatusCode::from_u16(CODE)
                .ok()
                .and_then(|s| s.canonical_reason())
                .unwrap_or("Response")
        };
        ctx.response_as::<T>(&CODE.to_string(), description);
    }
}

impl<T: OperationOutput> OperationOutput for Created<T> {
    fn describe(ctx: &mut OperationCtx<'_>) {
        Status::<201, T>::describe(ctx);
    }
}

impl<T: OperationOutput> OperationOutput for Accepted<T> {
    fn describe(ctx: &mut OperationCtx<'_>) {
        Status::<202, T>::describe(ctx);
    }
}

impl OperationOutput for NoContent {
    fn describe(ctx: &mut OperationCtx<'_>) {
        ctx.response(204, "Successful Response", None);
    }
}

/// The status is only known at run time, so the response is documented as `default`.
impl<T: OperationOutput> OperationOutput for (StatusCode, T) {
    fn describe(ctx: &mut OperationCtx<'_>) {
        ctx.response_as::<T>("default", "Response");
    }
}

/// A bare status: documented as `default`, with no body.
impl OperationOutput for StatusCode {
    fn describe(ctx: &mut OperationCtx<'_>) {
        ctx.op
            .responses
            .insert("default".into(), json!({ "description": "Response" }));
    }
}

fn text_response(ctx: &mut OperationCtx<'_>) {
    let entry = json!({
        "description": "Successful Response",
        "content": { "text/plain": { "schema": { "type": "string" } } },
    });
    ctx.op.responses.insert("200".into(), entry);
}

impl OperationOutput for String {
    fn describe(ctx: &mut OperationCtx<'_>) {
        text_response(ctx);
    }
}

impl OperationOutput for &'static str {
    fn describe(ctx: &mut OperationCtx<'_>) {
        text_response(ctx);
    }
}
