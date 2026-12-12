"""Renders the intermediate description as a Cargo project's source files."""
from __future__ import annotations

import json
import re

from .ir import App, Dependency, Enum, Route, Struct
from .security import uses_query_keys


def cargo_toml(app: App, crate: str, vetted: str) -> str:
    features = ", ".join(json.dumps(f) for f in ["derive", *sorted(app.garde_features)])
    extra = 'serde_urlencoded = "0.7"\n' if uses_query_keys(app.schemes) else ""
    return f"""[package]
name = "{crate}"
version = "0.1.0"
edition = "2024"

[dependencies]
axum = "0.8"
garde = {{ version = "0.23", features = [{features}] }}
schemars = {{ version = "1", features = ["derive"] }}
serde = {{ version = "1", features = ["derive"] }}
reqwest = {{ version = "0.13", default-features = false }}
serde_json = "1"
{extra}tokio = {{ version = "1", features = ["rt-multi-thread", "macros", "net"] }}
vetted = {vetted}
"""


def main_rs(app: App) -> str:
    mods = ["mod deps;"] if any(d.struct for d in app.dependencies) else []
    mods += ["mod security;"] if app.schemes else []
    routes = ["        .routes(vetted::routes![", *(f"            handlers::{r.handler}," for r in app.routes), "        ])"]
    return "\n".join([
        f"//! {app.title}, generated from `{app.target}` by fastapi2vetted.",
        "",
        *mods,
        "mod gateway;",
        "mod handlers;",
        "mod models;",
        "",
        "use vetted::ApiRouter;",
        "",
        "#[tokio::main]",
        "async fn main() {",
        f"    let api = ApiRouter::new({json.dumps(app.title)}, {json.dumps(app.version)})",
        *routes,
        "        .into_router();",
        "    let app = gateway::wrap(api);",
        "",
        '    let addr = std::env::var("ADDR").unwrap_or_else(|_| "127.0.0.1:8000".into());',
        "    let listener = tokio::net::TcpListener::bind(&addr)",
        "        .await",
        '        .expect("bind address");',
        '    println!("listening on http://{addr} (docs at /docs)");',
        '    axum::serve(listener, app).await.expect("serve");',
        "}",
        "",
    ])


def models_rs(app: App) -> str:
    any_input = any(s.input or not s.output for s in app.structs)
    lines = [
        "//! Request and response types ported from the FastAPI app's models and parameters.",
        "#![allow(dead_code)]",
        "",
        *(["use garde::Validate;"] if any_input else []),
        "use schemars::JsonSchema;",
        "use serde::{Deserialize, Serialize};",
        "",
    ]
    for enum in app.enums:
        lines += enum_block(enum)
    for struct in app.structs:
        lines += struct_block(struct)
    for helper in app.helpers.values():
        lines += [helper, ""]
    return "\n".join(lines)


def enum_block(enum: Enum) -> list[str]:
    lines = [f"/// {enum.doc}"] if enum.doc else []
    lines += ["#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]", f"pub enum {enum.name} {{"]
    for v in enum.variants:
        lines += [f"    #[serde(rename = {json.dumps(v.wire)})]", f"    {v.ident},"]
    return lines + ["}", ""]


def struct_block(struct: Struct) -> list[str]:
    reads = struct.input or not struct.output
    writes = struct.output or not struct.input
    derives = ["Debug", *(["Deserialize"] if reads else []), *(["Serialize"] if writes else []),
               *(["Validate"] if reads else []), "JsonSchema"]
    lines = [f"/// {struct.doc.splitlines()[0]}"] if struct.doc else []
    lines += [f"#[derive({', '.join(derives)})]", f"pub struct {struct.name} {{"]
    for f in struct.fields:
        if f.doc:
            lines.append(f"    /// {f.doc}")
        if f.wire != f.ident.removeprefix("r#"):
            lines.append(f"    #[serde(rename = {json.dumps(f.wire)})]")
        if reads and f.default:
            lines.append(f"    #[serde({f.default})]")
        if reads:
            lines.append(f"    #[garde({', '.join(f.garde)})]")
            lines += [f"    #[schemars({hint})]" for hint in f.schemars]
        lines.append(f"    pub {f.ident}: {f.rust_type},")
    return lines + ["}", ""]


def handlers_rs(app: App) -> str:
    text = "\n".join(handler_block(r) for r in app.routes)
    outputs = " ".join(r.output for r in app.routes)
    names = {s.name for s in app.structs} | {e.name for e in app.enums}
    used_models = sorted(n for n in names if re.search(rf"\b{n}\b", text))
    used_deps = sorted(d.struct for d in app.dependencies if d.struct and re.search(rf"\b{d.struct}\b", text))
    extractors = [x for x in ("Form", "Json", "Path", "Query") if f"{x}(" in text or f"{x}<" in text]
    statuses = [x for x in ("Accepted", "Created", "NoContent", "Status") if re.search(rf"\b{x}\b", outputs)]
    methods = [m.lower() for m in ("DELETE", "GET", "PATCH", "POST", "PUT") if any(r.method == m for r in app.routes)]
    lines = [
        "//! One handler per FastAPI route. Each answers 501 until its logic is ported (see PORTING.md);",
        "//! under `fastapi2vetted serve` those requests are answered by the FastAPI app instead.",
        "#![allow(unused_variables)]",
        "",
        "use axum::http::StatusCode;",
        f"use vetted::{{{', '.join(['HttpError', *statuses, *extractors, *methods])}}};",
        "",
    ]
    if used_deps:
        lines.append(f"use crate::deps::{brace(used_deps)};")
    if used_models:
        lines.append(f"use crate::models::{brace(used_models)};")
    used_schemes = sorted(s.struct for s in app.schemes if re.search(rf"\b{s.struct}\b", text))
    if used_schemes:
        lines.append(f"use crate::security::{brace(used_schemes)};")
    lines += [
        "",
        "fn not_ported() -> HttpError {",
        '    HttpError::new(StatusCode::NOT_IMPLEMENTED, "Not ported yet")',
        "}",
        "",
        text,
    ]
    return "\n".join(lines)


def brace(names: list[str]) -> str:
    return names[0] if len(names) == 1 else "{" + ", ".join(names) + "}"


def handler_block(route: Route) -> str:
    responses = ", ".join(f"{code} = {json.dumps(text)}" for code, text in route.responses)
    args = f"{json.dumps(route.path)}" + (f", responses({responses})" if responses else "")
    return (
        f"/// `{route.method} {route.path}`\n"
        f"#[{route.method.lower()}({args})]\n"
        f"pub async fn {route.handler}({', '.join(route.args)}) -> {route.output} {{\n"
        f"    Err(not_ported())\n"
        f"}}\n"
    )


def deps_rs(app: App) -> str:
    lines = [
        "//! Extractors for FastAPI dependencies that read headers. They check that required",
        "//! headers are present; the rest of each dependency's logic is listed in PORTING.md.",
        "#![allow(dead_code)]",
        "",
        "use axum::{",
        "    extract::FromRequestParts,",
        "    http::request::Parts,",
        "    response::{IntoResponse, Response},",
        "};",
        "use vetted::{Loc, OperationCtx, OperationInput, RequestValidationError};",
        "",
    ]
    deps = [d for d in app.dependencies if d.struct]
    for dep in deps:
        lines += dependency_block(dep)
    if any(h.required for d in deps for h in d.headers):
        lines += [
            "fn required_header(parts: &Parts, name: &str) -> Result<String, Response> {",
            "    optional_header(parts, name).ok_or_else(|| {",
            '        RequestValidationError::missing(vec![Loc::from("header"), Loc::from(name)]).into_response()',
            "    })",
            "}",
            "",
        ]
    lines += [
        "fn optional_header(parts: &Parts, name: &str) -> Option<String> {",
        "    parts.headers.get(name).and_then(|v| v.to_str().ok()).map(str::to_owned)",
        "}",
        "",
    ]
    return "\n".join(lines)


def dependency_block(dep: Dependency) -> list[str]:
    lines = [f"/// Headers read by `{dep.name}`.", f"pub struct {dep.struct} {{"]
    lines += [f"    pub {h.ident}: {'String' if h.required else 'Option<String>'}," for h in dep.headers]
    lines += [
        "}",
        "",
        f"impl<S: Send + Sync> FromRequestParts<S> for {dep.struct} {{",
        "    type Rejection = Response;",
        "",
        "    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {",
        "        Ok(Self {",
    ]
    for h in dep.headers:
        read = f'required_header(parts, "{h.wire}")?' if h.required else f'optional_header(parts, "{h.wire}")'
        lines.append(f"            {h.ident}: {read},")
    lines += [
        "        })",
        "    }",
        "}",
        "",
        f"impl OperationInput for {dep.struct} {{",
        "    fn describe(ctx: &mut OperationCtx<'_>) {",
        "        let schema = ctx.input_schema::<String>();",
    ]
    lines += [f'        ctx.param("header", "{h.wire}", {str(h.required).lower()}, schema.clone());' for h in dep.headers]
    lines += ["        ctx.validates();", "    }", "}", ""]
    return lines
