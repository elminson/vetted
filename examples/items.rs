//! The FastAPI reference app in `conformance/fastapi_ref`, ported to vetted.
//! Run: `PORT=18010 cargo run --example items`, then open http://127.0.0.1:18010/docs

use axum::{
    extract::FromRequestParts,
    http::{StatusCode, request::Parts},
    response::{IntoResponse, Response},
};
use garde::Validate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vetted::{
    ApiRouter, HttpError, Json, Loc, OperationCtx, OperationInput, Path, Query,
    RequestValidationError,
};

#[derive(Deserialize, Validate, JsonSchema)]
pub struct Item {
    #[garde(length(chars, min = 1, max = 50))]
    name: String,
    #[garde(custom(positive), range(max = 1e15))]
    #[schemars(extend("exclusiveMinimum" = 0))]
    price: f64,
    #[garde(inner(range(min = 0.0, max = 1e15)))]
    #[schemars(range(min = 0, max = 1e15))]
    tax: Option<f64>,
}

fn positive(value: &f64, _: &()) -> garde::Result {
    if *value > 0.0 {
        Ok(())
    } else {
        Err(garde::Error::new("Input should be greater than 0"))
    }
}

#[derive(Serialize, JsonSchema)]
pub struct ItemOut {
    name: String,
    price: f64,
    tax: Option<f64>,
    price_with_tax: f64,
}

#[derive(Serialize, JsonSchema)]
pub struct ReadItem {
    item_id: i64,
    q: Option<String>,
}

#[derive(Deserialize, Validate, JsonSchema)]
pub struct Search {
    #[garde(skip)]
    q: Option<String>,
}

#[derive(Deserialize, Validate, JsonSchema)]
pub struct Common {
    #[serde(default)]
    #[garde(skip)]
    skip: i64,
    #[serde(default = "default_limit")]
    #[garde(range(max = 100))]
    limit: i64,
}

fn default_limit() -> i64 {
    10
}

#[derive(Serialize, JsonSchema)]
pub struct Page {
    user: String,
    skip: i64,
    limit: i64,
}

/// A dependency: reads `x-token` and resolves the current user.
pub struct CurrentUser(&'static str);

impl<S: Send + Sync> FromRequestParts<S> for CurrentUser {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        match parts.headers.get("x-token").map(|v| v.as_bytes()) {
            None => Err(RequestValidationError::missing(vec![
                Loc::from("header"),
                Loc::from("x-token"),
            ])
            .into_response()),
            Some(b"secret") => Ok(CurrentUser("alice")),
            Some(_) => Err(HttpError::new(StatusCode::UNAUTHORIZED, "bad token").into_response()),
        }
    }
}

impl OperationInput for CurrentUser {
    fn describe(ctx: &mut OperationCtx<'_>) {
        let schema = ctx.input_schema::<String>();
        ctx.param("header", "x-token", true, schema);
        ctx.validates();
    }
}

async fn read_item(Path(item_id): Path<i64>, Query(s): Query<Search>) -> Json<ReadItem> {
    Json(ReadItem { item_id, q: s.q })
}

async fn create_item(Json(item): Json<Item>) -> Json<ItemOut> {
    let price_with_tax = item.price + item.tax.unwrap_or(0.0);
    Json(ItemOut {
        name: item.name,
        price: item.price,
        tax: item.tax,
        price_with_tax,
    })
}

async fn my_items(CurrentUser(user): CurrentUser, Query(c): Query<Common>) -> Json<Page> {
    Json(Page {
        user: user.into(),
        skip: c.skip,
        limit: c.limit,
    })
}

/// The example app, also used by the integration tests.
pub fn app() -> axum::Router {
    ApiRouter::new("bench", "1.0")
        .get("/items/{item_id}", read_item)
        .post("/items", create_item)
        .get("/users/me/items", my_items)
        .response(401, "Invalid token")
        .into_router()
}

#[tokio::main]
async fn main() {
    let port = std::env::var("PORT").unwrap_or_else(|_| "18010".into());
    let listener = tokio::net::TcpListener::bind(format!("127.0.0.1:{port}"))
        .await
        .unwrap();
    axum::serve(listener, app()).await.unwrap();
}
