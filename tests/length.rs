//! String lengths count characters, like FastAPI and the spec's maxLength.

use axum::{
    body::Body,
    http::{Request, header},
};
use garde::Validate;
use serde::Deserialize;
use tower::ServiceExt;
use vetted::{ApiRouter, Json};

#[derive(Deserialize, Validate, schemars::JsonSchema)]
struct Tag {
    #[garde(length(chars, min = 1, max = 3))]
    name: String,
}

async fn create(Json(tag): Json<Tag>) -> String {
    tag.name
}

async fn post(name: &str) -> u16 {
    let app = ApiRouter::new("length", "1.0")
        .post("/tags", create)
        .into_router();
    let body = serde_json::json!({ "name": name }).to_string();
    let req = Request::post("/tags")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .unwrap();
    app.oneshot(req).await.unwrap().status().as_u16()
}

#[tokio::test]
async fn multibyte_characters_count_once() {
    assert_eq!(post("ééé").await, 200);
    assert_eq!(post("🦀🦀🦀").await, 200);
    assert_eq!(post("éééé").await, 422);
    assert_eq!(post("").await, 422);
}
