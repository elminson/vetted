//! Routes declared with `#[get]`, `#[post]`, ... behave and document like chained ones.

use axum::{Router, body::Body, http::Request};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use vetted::ApiRouter;

mod handlers {
    use axum::{extract::State, http::StatusCode};
    use garde::Validate;
    use schemars::JsonSchema;
    use serde::{Deserialize, Serialize};
    use vetted::{HttpError, Json, Path, delete, get, post};

    #[derive(Deserialize, Validate, JsonSchema)]
    pub struct NewItem {
        #[garde(length(chars, min = 1, max = 50))]
        name: String,
    }

    #[derive(Serialize, JsonSchema)]
    pub struct Item {
        id: i64,
        name: String,
    }

    #[get("/items/{id}", responses(404 = "Item not found"))]
    pub async fn read_item(Path(id): Path<i64>) -> Result<Json<Item>, HttpError> {
        if id != 1 {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "Item not found"));
        }
        Ok(Json(Item {
            id,
            name: "pen".into(),
        }))
    }

    #[post("/items")]
    pub async fn create_item(Json(new): Json<NewItem>) -> Json<Item> {
        Json(Item {
            id: 2,
            name: new.name,
        })
    }

    #[delete("/items/{id}", responses(404 = "Item not found", 409 = "Item is in use",))]
    pub async fn delete_item(Path(id): Path<i64>) -> Result<Json<Item>, HttpError> {
        Err(HttpError::new(
            StatusCode::CONFLICT,
            format!("item {id} is in use"),
        ))
    }

    #[get("/count")]
    pub async fn count(State(total): State<i64>) -> Json<i64> {
        Json(total)
    }
}

fn app() -> Router {
    ApiRouter::<i64>::new("Shop", "1.0")
        .routes(vetted::routes![
            handlers::read_item,
            handlers::create_item,
            handlers::delete_item,
            handlers::count,
        ])
        .into_router()
        .with_state(7)
}

async fn call(method: &str, uri: &str, body: Option<&str>) -> (u16, Value) {
    let req = Request::builder().method(method).uri(uri);
    let req = match body {
        Some(b) => req
            .header("content-type", "application/json")
            .body(Body::from(b.to_owned())),
        None => req.body(Body::empty()),
    };
    let res = app().oneshot(req.unwrap()).await.unwrap();
    let status = res.status().as_u16();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn attribute_routes_answer() {
    assert_eq!(
        call("GET", "/items/1", None).await,
        (200, json!({ "id": 1, "name": "pen" }))
    );
    assert_eq!(
        call("GET", "/items/9", None).await,
        (404, json!({ "detail": "Item not found" }))
    );
    assert_eq!(
        call("POST", "/items", Some(r#"{"name":"cup"}"#)).await,
        (200, json!({ "id": 2, "name": "cup" }))
    );
    assert_eq!(call("DELETE", "/items/3", None).await.0, 409);
    assert_eq!(call("GET", "/count", None).await, (200, json!(7)));
}

#[tokio::test]
async fn attribute_routes_validate() {
    let (status, body) = call("POST", "/items", Some(r#"{"name":""}"#)).await;
    assert_eq!(status, 422);
    assert_eq!(body["detail"][0]["loc"], json!(["body", "name"]));
    let (status, body) = call("GET", "/items/abc", None).await;
    assert_eq!(status, 422);
    assert_eq!(body["detail"][0]["loc"], json!(["path", "id"]));
}

#[tokio::test]
async fn attribute_routes_are_documented() {
    let (_, spec) = call("GET", "/openapi.json", None).await;
    let item = &spec["paths"]["/items/{id}"];
    assert_eq!(
        item["get"]["responses"]["404"]["description"],
        "Item not found"
    );
    assert_eq!(
        item["delete"]["responses"]["409"]["description"],
        "Item is in use"
    );
    assert_eq!(item["get"]["parameters"][0]["name"], "id");
    assert!(spec["paths"]["/items"]["post"]["requestBody"].is_object());
    assert!(spec["paths"]["/count"]["get"].is_object());
}
