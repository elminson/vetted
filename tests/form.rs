//! `Form<T>` parses URL-encoded bodies, reports errors like FastAPI and documents the body.

use axum::{Router, body::Body, http::Request};
use garde::Validate;
use http_body_util::BodyExt;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tower::ServiceExt;
use vetted::{ApiRouter, Form, Json};

#[derive(Deserialize, Validate, JsonSchema)]
struct Login {
    #[garde(length(chars, min = 1))]
    username: String,
    #[garde(length(chars, min = 1))]
    password: String,
    #[garde(inner(pattern(r"^password$")))]
    #[schemars(pattern(r"^password$"))]
    grant_type: Option<String>,
}

#[derive(Serialize, JsonSchema)]
struct Token {
    access_token: String,
}

async fn login(Form(form): Form<Login>) -> Json<Token> {
    Json(Token {
        access_token: format!("{}:{}", form.username, form.password.len()),
    })
}

fn app() -> Router {
    ApiRouter::new("Auth", "1.0")
        .post("/login", login)
        .into_router()
}

async fn post(body: &str) -> (u16, Value) {
    let req = Request::post("/login")
        .header("content-type", "application/x-www-form-urlencoded")
        .body(Body::from(body.to_owned()))
        .unwrap();
    let res = app().oneshot(req).await.unwrap();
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
async fn parses_a_form() {
    let (status, body) =
        post("username=ada%40example.com&password=s3cret&grant_type=password").await;
    assert_eq!(
        (status, body),
        (200, json!({ "access_token": "ada@example.com:6" }))
    );
}

#[tokio::test]
async fn missing_fields_are_422_at_body() {
    let (status, body) = post("password=x").await;
    assert_eq!(status, 422);
    assert_eq!(locs(&body), vec![json!(["body", "username"])]);
    assert_eq!(body["detail"][0]["type"], "missing");
}

#[tokio::test]
async fn invalid_fields_are_422_at_body() {
    let (status, body) = post("username=&password=x&grant_type=implicit").await;
    assert_eq!(status, 422);
    let mut found = locs(&body);
    found.sort_by_key(|loc| loc.to_string());
    assert_eq!(
        found,
        vec![json!(["body", "grant_type"]), json!(["body", "username"])]
    );
}

#[tokio::test]
async fn documents_a_form_body() {
    let req = Request::get("/openapi.json").body(Body::empty()).unwrap();
    let res = app().oneshot(req).await.unwrap();
    let spec: Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let body = &spec["paths"]["/login"]["post"]["requestBody"];
    assert_eq!(body["required"], true);
    assert!(body["content"]["application/x-www-form-urlencoded"]["schema"].is_object());
    assert!(spec["paths"]["/login"]["post"]["responses"]["422"].is_object());
}
