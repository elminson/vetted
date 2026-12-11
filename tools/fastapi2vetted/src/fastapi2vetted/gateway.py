"""The generated `src/gateway.rs`: forwards what Rust does not handle yet to FastAPI."""

GATEWAY_RS = r'''//! Lets this app run in front of the FastAPI app while handlers are ported.
//!
//! With `FASTAPI_UPSTREAM` set, any request this app answers with 501 is replayed to
//! FastAPI: the handler stubs answer 501 until they are ported, and so does every path
//! this app does not define. Validation still happens here first.

use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    extract::{Request, State},
    http::{
        HeaderMap, StatusCode,
        header::{CONNECTION, CONTENT_LENGTH, HOST, TRANSFER_ENCODING},
        request::Parts,
    },
    middleware::{self, Next},
    response::{IntoResponse, Response},
};

const MAX_BODY: usize = 16 * 1024 * 1024;

/// Adds the 501 fallback and, when `FASTAPI_UPSTREAM` is set, the forwarding layer.
pub fn wrap(router: Router) -> Router {
    let router = router
        .fallback(not_ported)
        .method_not_allowed_fallback(not_ported);
    match std::env::var("FASTAPI_UPSTREAM") {
        Ok(base) => {
            let upstream = Upstream {
                base: base.trim_end_matches('/').to_owned(),
                client: reqwest::Client::new(),
            };
            router.layer(middleware::from_fn_with_state(upstream, forward_unported))
        }
        Err(_) => router,
    }
}

async fn not_ported() -> StatusCode {
    StatusCode::NOT_IMPLEMENTED
}

#[derive(Clone)]
struct Upstream {
    base: String,
    client: reqwest::Client,
}

async fn forward_unported(State(upstream): State<Upstream>, request: Request, next: Next) -> Response {
    let (parts, body) = request.into_parts();
    let Ok(bytes) = to_bytes(body, MAX_BODY).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    let replay = Request::from_parts(parts.clone(), Body::from(bytes.clone()));
    let response = next.run(replay).await;
    if response.status() != StatusCode::NOT_IMPLEMENTED {
        return response;
    }
    upstream.send(parts, bytes).await
}

impl Upstream {
    async fn send(&self, parts: Parts, body: Bytes) -> Response {
        let path = parts.uri.path_and_query().map_or("/", |p| p.as_str());
        let request = self
            .client
            .request(parts.method, format!("{}{path}", self.base))
            .headers(without_hop_headers(parts.headers, true))
            .body(body);
        let answer = match request.send().await {
            Ok(answer) => answer,
            Err(err) => return (StatusCode::BAD_GATEWAY, format!("FastAPI upstream: {err}")).into_response(),
        };
        let status = answer.status();
        let headers = without_hop_headers(answer.headers().clone(), false);
        let body = answer.bytes().await.unwrap_or_default();
        let mut response = (status, body).into_response();
        response.headers_mut().extend(headers);
        response
    }
}

/// Drops headers that describe one connection rather than the message.
fn without_hop_headers(mut headers: HeaderMap, request: bool) -> HeaderMap {
    for name in [CONNECTION, TRANSFER_ENCODING, CONTENT_LENGTH] {
        headers.remove(name);
    }
    if request {
        headers.remove(HOST);
    }
    headers
}
'''
