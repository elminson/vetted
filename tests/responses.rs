//! Success statuses other than 200: what the handler answers and where the spec documents it.

use axum::{
    body::Body,
    http::{Request, StatusCode},
    response::IntoResponse,
};
use http_body_util::BodyExt;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Value, json};
use tower::ServiceExt;
use vetted::{
    Accepted, ApiRouter, Created, HttpError, Json, NoContent, OperationOutput, Path, Status,
};

#[derive(Serialize, JsonSchema)]
struct Item {
    id: i64,
}

#[derive(Serialize, JsonSchema)]
struct Job {
    job: String,
}

async fn create() -> Created<Json<Item>> {
    Created(Json(Item { id: 1 }))
}

async fn create_or_fail(Path(id): Path<i64>) -> Result<Created<Json<Item>>, HttpError> {
    if id < 0 {
        return Err(HttpError::new(StatusCode::CONFLICT, "exists"));
    }
    Ok(Created(Json(Item { id })))
}

async fn enqueue() -> Accepted<Json<Job>> {
    Accepted(Json(Job { job: "j1".into() }))
}

async fn remove(Path(_): Path<i64>) -> NoContent {
    NoContent
}

async fn partial() -> Status<203, Json<Item>> {
    Status(Json(Item { id: 3 }))
}

async fn dynamic(Path(id): Path<i64>) -> (StatusCode, Json<Item>) {
    let status = if id == 0 {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    (status, Json(Item { id }))
}

async fn item_or_job(Path(id): Path<i64>) -> Result<Json<Item>, (StatusCode, Json<Job>)> {
    if id == 0 {
        return Err((
            StatusCode::ACCEPTED,
            Json(Job {
                job: "later".into(),
            }),
        ));
    }
    Ok(Json(Item { id }))
}

async fn bare() -> StatusCode {
    StatusCode::RESET_CONTENT
}

async fn text() -> String {
    "pong".into()
}

async fn opaque() -> impl IntoResponse + OperationOutput {
    Created(Json(Item { id: 9 }))
}

fn app() -> axum::Router {
    ApiRouter::new("responses", "1.0")
        .post("/items", create)
        .put("/items/{id}", create_or_fail)
        .response(409, "Already exists")
        .delete("/items/{id}", remove)
        .post("/jobs", enqueue)
        .get("/partial", partial)
        .get("/dynamic/{id}", dynamic)
        .get("/either/{id}", item_or_job)
        .get("/bare", bare)
        .get("/ping", text)
        .post("/opaque", opaque)
        .into_router()
}

async fn call(method: &str, uri: &str) -> (u16, Vec<u8>) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .unwrap();
    let res = app().oneshot(req).await.unwrap();
    let status = res.status().as_u16();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, bytes.to_vec())
}

async fn spec() -> Value {
    let (_, body) = call("GET", "/openapi.json").await;
    serde_json::from_slice(&body).unwrap()
}

fn statuses(op: &Value) -> Vec<String> {
    op["responses"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect()
}

fn schema_ref(response: &Value) -> &Value {
    &response["content"]["application/json"]["schema"]["$ref"]
}

#[tokio::test]
async fn handlers_answer_with_their_status() {
    let (status, body) = call("POST", "/items").await;
    assert_eq!(status, 201);
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        json!({ "id": 1 })
    );

    assert_eq!(call("PUT", "/items/2").await.0, 201);
    assert_eq!(call("PUT", "/items/-1").await.0, 409);
    assert_eq!(call("POST", "/jobs").await.0, 202);
    assert_eq!(call("GET", "/partial").await.0, 203);
    assert_eq!(call("GET", "/dynamic/0").await.0, 201);
    assert_eq!(call("GET", "/dynamic/1").await.0, 200);
    assert_eq!(call("GET", "/either/0").await.0, 202);
    assert_eq!(call("GET", "/bare").await.0, 205);
    assert_eq!(call("POST", "/opaque").await.0, 201);

    let (status, body) = call("DELETE", "/items/1").await;
    assert_eq!((status, body.len()), (204, 0));

    let (status, body) = call("GET", "/ping").await;
    assert_eq!((status, body.as_slice()), (200, b"pong".as_slice()));
}

#[tokio::test]
async fn spec_documents_the_real_status() {
    let spec = spec().await;
    let paths = &spec["paths"];

    let create = &paths["/items"]["post"];
    assert_eq!(statuses(create), ["201"]);
    assert_eq!(
        schema_ref(&create["responses"]["201"]),
        "#/components/schemas/Item"
    );

    let put = &paths["/items/{id}"]["put"];
    assert_eq!(statuses(put), ["201", "409", "422"]);

    let delete = &paths["/items/{id}"]["delete"];
    assert_eq!(statuses(delete), ["204", "422"]);
    assert!(delete["responses"]["204"].get("content").is_none());

    assert_eq!(statuses(&paths["/jobs"]["post"]), ["202"]);
    assert_eq!(statuses(&paths["/partial"]["get"]), ["203"]);
    assert_eq!(statuses(&paths["/opaque"]["post"]), ["201"]);
    assert_eq!(statuses(&paths["/bare"]["get"]), ["default"]);

    let dynamic = &paths["/dynamic/{id}"]["get"];
    assert_eq!(statuses(dynamic), ["422", "default"]);
    assert_eq!(
        schema_ref(&dynamic["responses"]["default"]),
        "#/components/schemas/Item"
    );

    let either = &paths["/either/{id}"]["get"];
    assert_eq!(statuses(either), ["200", "422", "default"]);
    assert_eq!(
        schema_ref(&either["responses"]["200"]),
        "#/components/schemas/Item"
    );
    assert_eq!(
        schema_ref(&either["responses"]["default"]),
        "#/components/schemas/Job"
    );

    let ping = &paths["/ping"]["get"]["responses"]["200"];
    assert_eq!(ping["content"]["text/plain"]["schema"]["type"], "string");
}
