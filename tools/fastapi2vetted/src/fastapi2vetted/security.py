"""FastAPI security dependencies (OAuth2PasswordBearer, HTTPBearer, APIKey*) as Rust extractors."""
from __future__ import annotations

import json
from dataclasses import dataclass

from fastapi.security import APIKeyCookie, APIKeyHeader, APIKeyQuery, HTTPBearer, OAuth2

# The answer each class gave before FastAPI added `make_not_authenticated_error`.
LEGACY = {OAuth2: (401, "Bearer"), HTTPBearer: (403, None), APIKeyHeader: (403, None),
          APIKeyQuery: (403, None), APIKeyCookie: (403, None)}


@dataclass
class Scheme:
    struct: str
    class_name: str
    reader: str
    optional: bool
    status: int
    detail: str
    challenge: str | None


def read_scheme(call, struct: str) -> Scheme | None:
    """Describes a security object, with the exact error the installed FastAPI raises."""
    reader = None
    if isinstance(call, OAuth2):
        reader = "oauth2_token(parts)"
    elif isinstance(call, HTTPBearer):
        reader = "http_bearer(parts)"
    elif isinstance(call, APIKeyHeader):
        reader = f"api_key_header(parts, {json.dumps(call.model.name.lower())})"
    elif isinstance(call, APIKeyQuery):
        reader = f"api_key_query(parts, {json.dumps(call.model.name)})"
    elif isinstance(call, APIKeyCookie):
        reader = f"api_key_cookie(parts, {json.dumps(call.model.name)})"
    if reader is None:
        return None
    status, detail, challenge = not_authenticated(call)
    return Scheme(struct, type(call).__name__, reader, not getattr(call, "auto_error", True),
                  status, detail, challenge)


def not_authenticated(call) -> tuple[int, str, str | None]:
    make = getattr(call, "make_not_authenticated_error", None)
    if make is not None:
        error = make()
        return error.status_code, str(error.detail), (error.headers or {}).get("WWW-Authenticate")
    status, challenge = next(v for cls, v in LEGACY.items() if isinstance(call, cls))
    return status, "Not authenticated", challenge


def security_rs(schemes: list[Scheme]) -> str:
    """The `src/security.rs` file: one extractor per scheme, plus only the helpers they use."""
    needed: list[str] = []
    for scheme in schemes:
        if not scheme.optional:
            needed.append("rejection")
        needed.append(scheme.reader.split("(")[0])
    helpers = resolve(needed)
    imports = {"FromRequestParts", "Parts", "Response", "OperationInput"}
    for name in helpers:
        imports |= HELPERS[name][1]
    http = [n for n in ("HeaderValue", "StatusCode") if n in imports]
    headers = [n for n in ("AUTHORIZATION", "COOKIE", "WWW_AUTHENTICATE") if n in imports]
    if headers:
        http.append(f"header::{brace(headers)}")
    http.append("request::Parts")
    response = brace([n for n in ("IntoResponse", "Response") if n in imports])
    vetted = brace([n for n in ("HttpError", "OperationInput") if n in imports])
    lines = [
        "//! Security schemes from the FastAPI app. Each answers like FastAPI's class does.",
        "#![allow(dead_code)]",
        "",
        "use axum::{",
        "    extract::FromRequestParts,",
        f"    http::{brace(http)},",
        f"    response::{response},",
        "};",
        f"use vetted::{vetted};",
        "",
    ]
    for scheme in schemes:
        lines += scheme_block(scheme)
    for name in helpers:
        lines += [HELPERS[name][0].strip(), ""]
    return "\n".join(lines)


def uses_query_keys(schemes: list[Scheme]) -> bool:
    return any(s.reader.startswith("api_key_query") for s in schemes)


def resolve(names: list[str]) -> list[str]:
    """The helpers named, plus the helpers they call, each once, in a stable order."""
    order: list[str] = []
    pending = list(dict.fromkeys(names))
    while pending:
        name = pending.pop(0)
        if name not in order:
            order.append(name)
            pending += [dep for dep in HELPERS[name][2] if dep not in order]
    return [name for name in HELPERS if name in order]


def brace(names: list[str]) -> str:
    return names[0] if len(names) == 1 else "{" + ", ".join(names) + "}"


def scheme_block(scheme: Scheme) -> list[str]:
    value = "Option<String>" if scheme.optional else "String"
    challenge = f"Some({json.dumps(scheme.challenge)})" if scheme.challenge else "None"
    found = "Ok(Self(found))" if scheme.optional else (
        f"found.map(Self).ok_or_else(|| rejection({scheme.status}, {json.dumps(scheme.detail)}, {challenge}))"
    )
    return [
        f"/// The credential `{scheme.class_name}` reads.",
        f"pub struct {scheme.struct}(pub {value});",
        "",
        f"impl<S: Send + Sync> FromRequestParts<S> for {scheme.struct} {{",
        "    type Rejection = Response;",
        "",
        "    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {",
        f"        let found = {scheme.reader};",
        f"        {found}",
        "    }",
        "}",
        "",
        f"impl OperationInput for {scheme.struct} {{}}",
        "",
    ]


HELPERS: dict[str, tuple[str, set[str], list[str]]] = {
    "rejection": (r'''
/// FastAPI's `HTTPException` for a missing or malformed credential.
fn rejection(status: u16, detail: &str, challenge: Option<&'static str>) -> Response {
    let status = StatusCode::from_u16(status).unwrap_or(StatusCode::UNAUTHORIZED);
    let mut response = HttpError::new(status, detail).into_response();
    if let Some(challenge) = challenge {
        response
            .headers_mut()
            .insert(WWW_AUTHENTICATE, HeaderValue::from_static(challenge));
    }
    response
}
''', {"HeaderValue", "StatusCode", "WWW_AUTHENTICATE", "HttpError", "IntoResponse"}, []),
    "scheme_param": (r'''
/// Splits `Authorization` like FastAPI's `get_authorization_scheme_param`.
fn scheme_param(parts: &Parts) -> Option<(&str, &str)> {
    let value = parts.headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, param) = value.split_once(' ').unwrap_or((value, ""));
    Some((scheme, param.trim()))
}
''', {"AUTHORIZATION"}, []),
    "oauth2_token": (r'''
fn oauth2_token(parts: &Parts) -> Option<String> {
    let (scheme, param) = scheme_param(parts)?;
    scheme.eq_ignore_ascii_case("bearer").then(|| param.to_owned())
}
''', set(), ["scheme_param"]),
    "http_bearer": (r'''
fn http_bearer(parts: &Parts) -> Option<String> {
    let (scheme, param) = scheme_param(parts)?;
    let valid = !scheme.is_empty() && !param.is_empty() && scheme.eq_ignore_ascii_case("bearer");
    valid.then(|| param.to_owned())
}
''', set(), ["scheme_param"]),
    "api_key_header": (r'''
fn api_key_header(parts: &Parts, name: &str) -> Option<String> {
    let value = parts.headers.get(name)?.to_str().ok()?;
    (!value.is_empty()).then(|| value.to_owned())
}
''', set(), []),
    "api_key_query": (r'''
fn api_key_query(parts: &Parts, name: &str) -> Option<String> {
    serde_urlencoded::from_str::<Vec<(String, String)>>(parts.uri.query()?)
        .ok()?
        .into_iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
        .filter(|value| !value.is_empty())
}
''', set(), []),
    "api_key_cookie": (r'''
fn api_key_cookie(parts: &Parts, name: &str) -> Option<String> {
    let cookies = parts.headers.get(COOKIE)?.to_str().ok()?;
    cookies
        .split(';')
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.to_owned())
        .filter(|value| !value.is_empty())
}
''', {"COOKIE"}, []),
}
