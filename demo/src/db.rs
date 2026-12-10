//! SQLite access: one `items` table, created on startup.

use std::{str::FromStr, time::Duration};

use axum::http::StatusCode;
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use vetted::HttpError;

use crate::Item;

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    price REAL NOT NULL
)";

/// Opens (or creates) the database file in WAL mode and applies the schema.
pub async fn open(path: &str) -> Result<SqlitePool, sqlx::Error> {
    let options = SqliteConnectOptions::from_str(&format!("sqlite://{path}"))?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .busy_timeout(Duration::from_secs(5));
    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await?;
    sqlx::query(SCHEMA).execute(&pool).await?;
    Ok(pool)
}

/// Logs the real error and answers 500 without leaking details.
fn internal(err: sqlx::Error) -> HttpError {
    eprintln!("database error: {err}");
    HttpError::new(StatusCode::INTERNAL_SERVER_ERROR, "Database error")
}

pub async fn list(db: &SqlitePool, skip: i64, limit: i64) -> Result<Vec<Item>, HttpError> {
    sqlx::query_as("SELECT id, name, price FROM items ORDER BY id LIMIT ? OFFSET ?")
        .bind(limit)
        .bind(skip)
        .fetch_all(db)
        .await
        .map_err(internal)
}

pub async fn insert(db: &SqlitePool, name: &str, price: f64) -> Result<Item, HttpError> {
    sqlx::query_as("INSERT INTO items (name, price) VALUES (?, ?) RETURNING id, name, price")
        .bind(name)
        .bind(price)
        .fetch_one(db)
        .await
        .map_err(internal)
}

pub async fn get(db: &SqlitePool, id: i64) -> Result<Option<Item>, HttpError> {
    sqlx::query_as("SELECT id, name, price FROM items WHERE id = ?")
        .bind(id)
        .fetch_optional(db)
        .await
        .map_err(internal)
}

pub async fn delete(db: &SqlitePool, id: i64) -> Result<Option<Item>, HttpError> {
    sqlx::query_as("DELETE FROM items WHERE id = ? RETURNING id, name, price")
        .bind(id)
        .fetch_optional(db)
        .await
        .map_err(internal)
}
