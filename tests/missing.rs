//! A 422 lists every missing required field, in declaration order, like FastAPI.
#![allow(dead_code)]

use axum::{
    body::Body,
    http::{Request, header},
};
use garde::Validate;
use http_body_util::BodyExt;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use tower::ServiceExt;
use vetted::{ApiRouter, Form, Json, Query};

#[derive(Deserialize, Validate, JsonSchema)]
struct Address {
    #[garde(skip)]
    street: String,
    #[garde(skip)]
    city: String,
}

#[derive(Deserialize, Validate, JsonSchema)]
struct Order {
    #[garde(skip)]
    name: String,
    #[garde(skip)]
    note: Option<String>,
    #[garde(skip)]
    #[serde(rename = "unitPrice")]
    unit_price: f64,
    #[garde(dive)]
    address: Address,
    #[garde(dive)]
    lines: Vec<Address>,
}

#[derive(Deserialize, Validate, JsonSchema)]
struct Search {
    #[garde(skip)]
    term: String,
    #[garde(skip)]
    page: i64,
    #[garde(skip)]
    size: Option<i64>,
}

async fn order(Json(_): Json<Order>) {}
async fn search(Query(_): Query<Search>) {}
async fn login(Form(_): Form<Search>) {}

async fn locs(req: Request<Body>) -> Vec<Value> {
    let app = ApiRouter::new("missing", "1.0")
        .post("/orders", order)
        .get("/search", search)
        .post("/login", login)
        .into_router();
    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), 422);
    let body: Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    body["detail"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            assert_eq!(e["type"], "missing");
            e["loc"].clone()
        })
        .collect()
}

async fn order_locs(body: Value) -> Vec<Value> {
    let req = Request::post("/orders")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    locs(req).await
}

#[tokio::test]
async fn top_level_fields_in_declaration_order() {
    assert_eq!(
        order_locs(json!({ "note": "x" })).await,
        [
            json!(["body", "name"]),
            json!(["body", "unitPrice"]),
            json!(["body", "address"]),
            json!(["body", "lines"]),
        ]
    );
}

#[tokio::test]
async fn nested_objects_and_list_items() {
    let full = |address: Value, lines: Value| json!({ "name": "n", "unitPrice": 1.0, "address": address, "lines": lines });
    assert_eq!(
        order_locs(full(json!({}), json!([]))).await,
        [
            json!(["body", "address", "street"]),
            json!(["body", "address", "city"])
        ]
    );
    let street = json!({ "street": "s", "city": "c" });
    assert_eq!(
        order_locs(full(street.clone(), json!([street, {}]))).await,
        [
            json!(["body", "lines", 1, "street"]),
            json!(["body", "lines", 1, "city"])
        ]
    );
}

#[tokio::test]
async fn query_and_form() {
    let req = Request::get("/search?size=3").body(Body::empty()).unwrap();
    assert_eq!(
        locs(req).await,
        [json!(["query", "term"]), json!(["query", "page"])]
    );

    let req = Request::post("/login")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from("size=3"))
        .unwrap();
    assert_eq!(
        locs(req).await,
        [json!(["body", "term"]), json!(["body", "page"])]
    );
}
