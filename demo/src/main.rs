//! Items API on vetted + SQLite. Settings come from `ADDR` and `DATABASE_PATH`.

mod db;

use axum::{extract::State, http::StatusCode};
use garde::Validate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use vetted::{ApiRouter, HttpError, Json, Path, Query};

#[derive(Deserialize, Validate, JsonSchema)]
pub struct NewItem {
    #[garde(length(chars, min = 1, max = 100))]
    name: String,
    #[garde(range(min = 0.0, max = 1e9))]
    price: f64,
}

#[derive(Serialize, JsonSchema, sqlx::FromRow)]
pub struct Item {
    id: i64,
    name: String,
    price: f64,
}

#[derive(Deserialize, Validate, JsonSchema)]
pub struct Page {
    #[serde(default)]
    #[garde(range(min = 0))]
    skip: i64,
    #[serde(default = "default_limit")]
    #[garde(range(min = 1, max = 100))]
    limit: i64,
}

fn default_limit() -> i64 {
    20
}

type ApiResult<T> = Result<Json<T>, HttpError>;

fn not_found() -> HttpError {
    HttpError::new(StatusCode::NOT_FOUND, "Item not found")
}

async fn list_items(
    State(db): State<SqlitePool>,
    Query(page): Query<Page>,
) -> ApiResult<Vec<Item>> {
    db::list(&db, page.skip, page.limit).await.map(Json)
}

async fn create_item(State(db): State<SqlitePool>, Json(new): Json<NewItem>) -> ApiResult<Item> {
    db::insert(&db, &new.name, new.price).await.map(Json)
}

async fn read_item(State(db): State<SqlitePool>, Path(id): Path<i64>) -> ApiResult<Item> {
    db::get(&db, id).await?.map(Json).ok_or_else(not_found)
}

async fn delete_item(State(db): State<SqlitePool>, Path(id): Path<i64>) -> ApiResult<Item> {
    db::delete(&db, id).await?.map(Json).ok_or_else(not_found)
}

#[tokio::main]
async fn main() {
    let addr = std::env::var("ADDR").unwrap_or_else(|_| "127.0.0.1:18020".into());
    let path = std::env::var("DATABASE_PATH").unwrap_or_else(|_| "items.db".into());
    let pool = db::open(&path).await.expect("open database");

    let app = ApiRouter::<SqlitePool>::new("Items", "1.0")
        .get("/items", list_items)
        .post("/items", create_item)
        .get("/items/{id}", read_item)
        .response(404, "Item not found")
        .delete("/items/{id}", delete_item)
        .response(404, "Item not found")
        .into_router()
        .with_state(pool.clone());

    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .expect("bind address");
    println!("listening on http://{addr} (docs at /docs, database {path})");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown())
        .await
        .expect("serve");
    pool.close().await;
}

/// Resolves on Ctrl-C or SIGTERM, so `docker stop` closes the database cleanly.
async fn shutdown() {
    let ctrl_c = async { tokio::signal::ctrl_c().await.expect("ctrl-c handler") };
    #[cfg(unix)]
    let term = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("sigterm handler")
            .recv()
            .await;
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
}
