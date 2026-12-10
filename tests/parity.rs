//! The example app must answer bad input the way FastAPI does: status, and the `loc` of every error.

#[allow(dead_code)]
#[path = "../examples/items.rs"]
mod items;

use axum::{body::Body, http::Request};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

async fn call(
    method: &str,
    uri: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> (u16, Value) {
    let mut req = Request::builder().method(method).uri(uri);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let req = match body {
        Some(b) => req
            .header("content-type", "application/json")
            .body(Body::from(b.to_owned())),
        None => req.body(Body::empty()),
    };
    let res = items::app().oneshot(req.unwrap()).await.unwrap();
    let status = res.status().as_u16();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn locs(body: &Value) -> Vec<Value> {
    body["detail"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["loc"].clone())
        .collect()
}

#[tokio::test]
async fn valid_requests_succeed() {
    let (status, body) = call("GET", "/items/5?q=hi", &[], None).await;
    assert_eq!((status, body), (200, json!({ "item_id": 5, "q": "hi" })));

    let (status, body) = call(
        "POST",
        "/items",
        &[],
        Some(r#"{"name":"pen","price":2,"tax":0.5}"#),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(body["price_with_tax"], 2.5);

    let (status, body) = call("GET", "/users/me/items", &[("x-token", "secret")], None).await;
    assert_eq!(
        (status, body),
        (200, json!({ "user": "alice", "skip": 0, "limit": 10 }))
    );
}

#[tokio::test]
async fn body_errors_list_every_field() {
    let (status, body) = call("POST", "/items", &[], Some(r#"{"name":"","price":-1}"#)).await;
    assert_eq!(status, 422);
    assert_eq!(
        locs(&body),
        vec![json!(["body", "name"]), json!(["body", "price"])]
    );

    let (status, body) = call("POST", "/items", &[], Some(r#"{"name":"x"}"#)).await;
    assert_eq!(status, 422);
    assert_eq!(body["detail"][0]["type"], "missing");
    assert_eq!(locs(&body), vec![json!(["body", "price"])]);
}

#[tokio::test]
async fn malformed_json_is_422() {
    let (status, body) = call("POST", "/items", &[], Some(r#"{"name":"#)).await;
    assert_eq!(status, 422);
    assert_eq!(body["detail"][0]["type"], "json_invalid");
}

#[tokio::test]
async fn params_and_headers_are_named() {
    let (status, body) = call("GET", "/items/abc", &[], None).await;
    assert_eq!(
        (status, locs(&body)),
        (422, vec![json!(["path", "item_id"])])
    );

    let (status, body) = call(
        "GET",
        "/users/me/items?limit=500",
        &[("x-token", "secret")],
        None,
    )
    .await;
    assert_eq!(
        (status, locs(&body)),
        (422, vec![json!(["query", "limit"])])
    );

    let (status, body) = call("GET", "/users/me/items", &[], None).await;
    assert_eq!(
        (status, locs(&body)),
        (422, vec![json!(["header", "x-token"])])
    );

    let (status, body) = call("GET", "/users/me/items", &[("x-token", "nope")], None).await;
    assert_eq!((status, body), (401, json!({ "detail": "bad token" })));
}

#[tokio::test]
async fn spec_matches_the_handlers() {
    let (status, spec) = call("GET", "/openapi.json", &[], None).await;
    assert_eq!(status, 200);
    assert_eq!(spec["openapi"], "3.1.0");

    let read = &spec["paths"]["/items/{item_id}"]["get"];
    assert_eq!(read["parameters"][0]["name"], "item_id");
    assert!(read["responses"]["422"].is_object());

    let item = &spec["components"]["schemas"]["Item"]["properties"];
    assert_eq!(item["name"]["minLength"], 1);
    assert_eq!(item["price"]["exclusiveMinimum"], 0);
    assert_eq!(item["tax"]["minimum"], 0);

    let mine = &spec["paths"]["/users/me/items"]["get"];
    assert!(mine["responses"]["401"].is_object());
    assert_eq!(mine["parameters"][0]["name"], "x-token");
}
