//! Assembles operations and schema definitions into one OpenAPI 3.1 document.

use std::collections::{BTreeMap, BTreeSet};

use schemars::{
    SchemaGenerator,
    generate::{Contract, SchemaSettings},
};
use serde_json::{Map, Value, json};

use super::{Operation, OperationCtx, OperationHandler};

const REF_PREFIX: &str = "#/components/schemas/";

/// Collects operations as routes are registered and renders the final document.
pub struct SpecBuilder {
    title: String,
    version: String,
    input: SchemaGenerator,
    output: SchemaGenerator,
    ops: Vec<(String, String, Operation)>,
}

fn generator(contract: Contract) -> SchemaGenerator {
    let mut settings = SchemaSettings::draft2020_12();
    settings.definitions_path = "/components/schemas".into();
    settings.contract = contract;
    settings.into_generator()
}

/// `read_item` -> `Read Item`, matching FastAPI's default summaries.
fn summary(name: &str) -> String {
    name.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| w[..1].to_uppercase() + &w[1..])
        .collect::<Vec<_>>()
        .join(" ")
}

/// Names inside `{...}` in a route template, in order; `{*rest}` yields `rest`.
fn template_names(path: &str) -> Vec<String> {
    path.split('{')
        .skip(1)
        .filter_map(|s| s.split_once('}'))
        .map(|(n, _)| n.trim_start_matches('*').to_owned())
        .collect()
}

impl SpecBuilder {
    pub fn new(title: &str, version: &str) -> Self {
        Self {
            title: title.into(),
            version: version.into(),
            input: generator(Contract::Deserialize),
            output: generator(Contract::Serialize),
            ops: Vec::new(),
        }
    }

    /// Describes handler `H` at `method path` and returns the operation's index.
    pub fn add<H: OperationHandler<I, O>, I, O>(&mut self, method: &str, path: &str) -> usize {
        let name = std::any::type_name::<H>()
            .rsplit("::")
            .next()
            .unwrap_or("handler")
            .to_owned();
        let mut ctx = OperationCtx {
            input: &mut self.input,
            output: &mut self.output,
            path_names: template_names(path),
            op: Operation {
                summary: summary(&name),
                operation_id: name,
                ..Operation::default()
            },
        };
        H::describe(&mut ctx);
        let op = ctx.op;
        self.ops.push((path.to_owned(), method.to_owned(), op));
        self.ops.len() - 1
    }

    /// Documents an extra status (e.g. 401 from an `HttpError`) on operation `index`.
    pub fn add_response(&mut self, index: usize, status: u16, description: &str) {
        let schema = json!({ "type": "object", "properties": { "detail": { "type": "string" } } });
        let entry = json!({ "description": description, "content": { "application/json": { "schema": schema } } });
        self.ops[index]
            .2
            .responses
            .insert(status.to_string(), entry);
    }

    /// Renders the document. Types whose input and output schemas differ become `Name-Input`/`Name-Output`.
    pub fn to_json(mut self) -> Value {
        let input_defs = self.input.take_definitions(true);
        let output_defs = self.output.take_definitions(true);
        let split: BTreeSet<String> = input_defs
            .iter()
            .filter(|(k, v)| output_defs.get(*k).is_some_and(|o| o != *v))
            .map(|(k, _)| k.clone())
            .collect();

        let mut schemas = Map::new();
        for (side, defs) in [("Input", input_defs), ("Output", output_defs)] {
            for (name, mut schema) in defs {
                rename_refs(&mut schema, &split, side);
                let key = if split.contains(&name) {
                    format!("{name}-{side}")
                } else {
                    name
                };
                schemas.insert(key, schema);
            }
        }

        let mut paths: BTreeMap<String, Map<String, Value>> = BTreeMap::new();
        let mut uses_validation = false;
        for (path, method, mut op) in self.ops {
            let mut params = Value::Array(op.parameters);
            rename_refs(&mut params, &split, "Input");
            let mut entry = json!({ "operationId": op.operation_id, "summary": op.summary, "parameters": params });
            if let Some(mut body) = op.request_body {
                rename_refs(&mut body, &split, "Input");
                entry["requestBody"] = body;
            }
            if op.responses.is_empty() {
                op.responses.insert(
                    "200".into(),
                    json!({ "description": "Successful Response" }),
                );
            }
            if op.validates {
                uses_validation = true;
                let schema = json!({ "$ref": format!("{REF_PREFIX}HTTPValidationError") });
                let body = json!({ "description": "Validation Error", "content": { "application/json": { "schema": schema } } });
                op.responses.insert("422".into(), body);
            }
            let mut responses = serde_json::to_value(op.responses).unwrap_or_default();
            rename_refs(&mut responses, &split, "Output");
            entry["responses"] = responses;
            paths.entry(path).or_default().insert(method, entry);
        }
        if uses_validation {
            schemas.extend(validation_schemas());
        }

        json!({
            "openapi": "3.1.0",
            "info": { "title": self.title, "version": self.version },
            "paths": paths,
            "components": { "schemas": schemas },
        })
    }
}

/// Points `$ref`s at the side-specific name for every type in `split`.
fn rename_refs(value: &mut Value, split: &BTreeSet<String>, side: &str) {
    match value {
        Value::Object(map) => {
            if let Some(Value::String(target)) = map.get_mut("$ref")
                && let Some(name) = target.strip_prefix(REF_PREFIX)
                && split.contains(name)
            {
                *target = format!("{REF_PREFIX}{name}-{side}");
            }
            map.values_mut().for_each(|v| rename_refs(v, split, side));
        }
        Value::Array(items) => items.iter_mut().for_each(|v| rename_refs(v, split, side)),
        _ => {}
    }
}

/// The `HTTPValidationError` and `ValidationError` schemas FastAPI publishes.
fn validation_schemas() -> Map<String, Value> {
    let item = json!({
        "type": "object",
        "title": "ValidationError",
        "required": ["loc", "msg", "type"],
        "properties": {
            "loc": { "type": "array", "items": { "anyOf": [{ "type": "string" }, { "type": "integer" }] } },
            "msg": { "type": "string" },
            "type": { "type": "string" },
            "input": {}
        }
    });
    let wrapper = json!({
        "type": "object",
        "title": "HTTPValidationError",
        "properties": { "detail": { "type": "array", "items": { "$ref": format!("{REF_PREFIX}ValidationError") } } }
    });
    Map::from_iter([
        ("ValidationError".into(), item),
        ("HTTPValidationError".into(), wrapper),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_from_template_and_fn() {
        assert_eq!(
            template_names("/users/{user_id}/files/{*path}"),
            vec!["user_id", "path"]
        );
        assert_eq!(summary("read_item"), "Read Item");
    }

    #[test]
    fn renames_only_split_types() {
        let split = BTreeSet::from(["Item".to_owned()]);
        let mut v = json!({ "a": { "$ref": "#/components/schemas/Item" }, "b": { "$ref": "#/components/schemas/Other" } });
        rename_refs(&mut v, &split, "Input");
        assert_eq!(v["a"]["$ref"], "#/components/schemas/Item-Input");
        assert_eq!(v["b"]["$ref"], "#/components/schemas/Other");
    }
}
