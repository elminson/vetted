//! Database helpers from `app.crud`.

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;
use vetted::HttpError;

use crate::models::{ItemPublic, UserPublic};
use crate::security::verify_password;

/// Argon2 hash of a random password, verified when the email is unknown so the answer
/// takes as long as for a known one (`DUMMY_HASH` in `app.crud`).
const DUMMY_HASH: &str = "$argon2id$v=19$m=65536,t=3,p=4$MjQyZWE1MzBjYjJlZTI0Yw$YTU4NGM5ZTZmYjE2NzZlZjY0ZWY3ZGRkY2U2OWFjNjk";

/// A row of the `user` table.
#[derive(sqlx::FromRow)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub is_active: bool,
    pub is_superuser: bool,
    pub full_name: Option<String>,
    pub hashed_password: String,
    pub created_at: Option<DateTime<Utc>>,
}

impl User {
    /// The `UserPublic` FastAPI serializes from this row.
    pub fn public(&self) -> UserPublic {
        UserPublic {
            email: self.email.clone(),
            is_active: self.is_active,
            is_superuser: self.is_superuser,
            full_name: self.full_name.clone(),
            id: self.id.to_string(),
            created_at: self.created_at.as_ref().map(iso_datetime),
        }
    }
}

/// `SELECT` of every `User` field, a literal so sqlx accepts the query as static SQL.
macro_rules! select_user {
    ($where:literal) => {
        concat!(
            r#"SELECT id, email, is_active, is_superuser, full_name, hashed_password, created_at FROM "user" "#,
            $where
        )
    };
}

/// A datetime as pydantic writes it in JSON: microseconds only when non-zero, `Z` for UTC.
pub fn iso_datetime(at: &DateTime<Utc>) -> String {
    let micros = at.timestamp_subsec_micros();
    let seconds = at.format("%Y-%m-%dT%H:%M:%S");
    if micros == 0 {
        format!("{seconds}Z")
    } else {
        format!("{seconds}.{micros:06}Z")
    }
}

/// What FastAPI answers for an unhandled exception (database or hashing failure).
pub fn internal_error() -> HttpError {
    HttpError::new(StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error")
}

pub async fn get_user_by_email(db: &PgPool, email: &str) -> Result<Option<User>, HttpError> {
    sqlx::query_as::<_, User>(select_user!("WHERE email = $1 LIMIT 1"))
    .bind(email)
    .fetch_optional(db)
    .await
    .map_err(|_| internal_error())
}

/// `session.get(User, id)` with the id as given: PostgreSQL parses the text as a UUID
/// (`%(pk_1)s::UUID`), so malformed text is a database error (500), and no id matches nothing.
pub async fn get_user(db: &PgPool, id: Option<&str>) -> Result<Option<User>, HttpError> {
    sqlx::query_as::<_, User>(select_user!("WHERE id = $1::text::uuid"))
    .bind(id)
    .fetch_optional(db)
    .await
    .map_err(|_| internal_error())
}

/// `select(func.count()).select_from(User)`: the number of users.
pub async fn count_users(db: &PgPool) -> Result<i64, HttpError> {
    sqlx::query_scalar(r#"SELECT count(*) FROM "user""#)
        .fetch_one(db)
        .await
        .map_err(|_| internal_error())
}

/// One page of users, newest first. PostgreSQL rejects a negative offset or limit,
/// a database error (500) as in the FastAPI app.
pub async fn get_users(db: &PgPool, skip: i64, limit: i64) -> Result<Vec<User>, HttpError> {
    sqlx::query_as::<_, User>(select_user!("ORDER BY created_at DESC LIMIT $1 OFFSET $2"))
        .bind(limit)
        .bind(skip)
        .fetch_all(db)
        .await
        .map_err(|_| internal_error())
}

/// `crud.authenticate`: the user when the password matches, storing an upgraded hash.
pub async fn authenticate(
    db: &PgPool,
    email: &str,
    password: &str,
) -> Result<Option<User>, HttpError> {
    let Some(mut user) = get_user_by_email(db, email).await? else {
        let password = password.to_owned();
        hash_work(move || verify_password(&password, DUMMY_HASH)).await?;
        return Ok(None);
    };
    let (password, stored) = (password.to_owned(), user.hashed_password.clone());
    let (verified, updated) = hash_work(move || verify_password(&password, &stored)).await?;
    if !verified {
        return Ok(None);
    }
    if let Some(updated) = updated {
        sqlx::query(r#"UPDATE "user" SET hashed_password = $1 WHERE id = $2"#)
            .bind(&updated)
            .bind(user.id)
            .execute(db)
            .await
            .map_err(|_| internal_error())?;
        user.hashed_password = updated;
    }
    Ok(Some(user))
}

/// `crud.create_user`: inserts the user with a new `uuid4` id, `created_at` now (UTC) and the
/// Argon2 hash of the password, and returns the stored row (`session.refresh`).
pub async fn create_user(
    db: &PgPool,
    email: &str,
    password: &str,
    full_name: Option<&str>,
    is_active: bool,
    is_superuser: bool,
) -> Result<User, HttpError> {
    let password = password.to_owned();
    let hashed_password = hash_work(move || crate::security::get_password_hash(&password)).await?;
    sqlx::query_as::<_, User>(
        r#"INSERT INTO "user" (id, email, is_active, is_superuser, full_name, hashed_password, created_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7)
           RETURNING id, email, is_active, is_superuser, full_name, hashed_password, created_at"#,
    )
    .bind(Uuid::new_v4())
    .bind(email)
    .bind(is_active)
    .bind(is_superuser)
    .bind(full_name)
    .bind(&hashed_password)
    .bind(Utc::now())
    .fetch_one(db)
    .await
    .map_err(|_| internal_error())
}

/// `verify_password(...)[0]`: whether `password` matches the stored hash. The upgraded hash
/// pwdlib also returns is dropped, as the callers that only check a password do.
pub async fn password_matches(password: &str, hashed_password: &str) -> Result<bool, HttpError> {
    let (password, stored) = (password.to_owned(), hashed_password.to_owned());
    let (verified, _) = hash_work(move || verify_password(&password, &stored)).await?;
    Ok(verified)
}

/// `crud.update_user` with only `password` set: stores the Argon2 hash of the new password.
pub async fn update_password(db: &PgPool, user: &mut User, password: &str) -> Result<(), HttpError> {
    let password = password.to_owned();
    let hashed_password = hash_work(move || crate::security::get_password_hash(&password)).await?;
    sqlx::query(r#"UPDATE "user" SET hashed_password = $1 WHERE id = $2"#)
        .bind(&hashed_password)
        .bind(user.id)
        .execute(db)
        .await
        .map_err(|_| internal_error())?;
    user.hashed_password = hashed_password;
    Ok(())
}

/// `user.sqlmodel_update(...)`, `commit` and `refresh` for the fields that were set: the outer
/// `Option` is whether a field is set, the inner its new value (a `null` email breaks the column's
/// NOT NULL constraint, an `IntegrityError` that FastAPI answers with 500).
pub async fn update_user_fields(
    db: &PgPool,
    id: Uuid,
    full_name: Option<Option<&str>>,
    email: Option<Option<&str>>,
) -> Result<User, HttpError> {
    sqlx::query_as::<_, User>(
        r#"UPDATE "user"
           SET full_name = CASE WHEN $2 THEN $3 ELSE full_name END,
               email = CASE WHEN $4 THEN $5 ELSE email END
           WHERE id = $1
           RETURNING id, email, is_active, is_superuser, full_name, hashed_password, created_at"#,
    )
    .bind(id)
    .bind(full_name.is_some())
    .bind(full_name.flatten())
    .bind(email.is_some())
    .bind(email.flatten())
    .fetch_one(db)
    .await
    .map_err(|_| internal_error())
}

/// The fields of a `UserUpdate` body: the outer `Option` is whether a field is set
/// (`model_dump(exclude_unset=True)`), the inner its new value.
pub struct UserChanges<'a> {
    pub email: Option<Option<&'a str>>,
    pub is_active: Option<Option<bool>>,
    pub is_superuser: Option<Option<bool>>,
    pub full_name: Option<Option<&'a str>>,
    pub password: Option<Option<&'a str>>,
}

/// `crud.update_user`: sets the fields that were set, plus `hashed_password` when `password` was,
/// in one commit, and returns the stored row (`session.refresh`). A `null` password fails in
/// `get_password_hash` before anything is written; a `null` email, `is_active` or `is_superuser`
/// breaks the column's NOT NULL constraint. FastAPI answers both with 500.
pub async fn update_user(db: &PgPool, id: Uuid, changes: UserChanges<'_>) -> Result<User, HttpError> {
    let hashed_password = match changes.password {
        None => None,
        Some(None) => return Err(internal_error()),
        Some(Some(password)) => {
            let password = password.to_owned();
            Some(hash_work(move || crate::security::get_password_hash(&password)).await?)
        }
    };
    sqlx::query_as::<_, User>(
        r#"UPDATE "user"
           SET email = CASE WHEN $2 THEN $3 ELSE email END,
               is_active = CASE WHEN $4 THEN $5 ELSE is_active END,
               is_superuser = CASE WHEN $6 THEN $7 ELSE is_superuser END,
               full_name = CASE WHEN $8 THEN $9 ELSE full_name END,
               hashed_password = COALESCE($10, hashed_password)
           WHERE id = $1
           RETURNING id, email, is_active, is_superuser, full_name, hashed_password, created_at"#,
    )
    .bind(id)
    .bind(changes.email.is_some())
    .bind(changes.email.flatten())
    .bind(changes.is_active.is_some())
    .bind(changes.is_active.flatten())
    .bind(changes.is_superuser.is_some())
    .bind(changes.is_superuser.flatten())
    .bind(changes.full_name.is_some())
    .bind(changes.full_name.flatten())
    .bind(hashed_password)
    .fetch_one(db)
    .await
    .map_err(|_| internal_error())
}

/// Runs a password hash off the async workers: Argon2 here uses 64 MiB and noticeable CPU.
async fn hash_work<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, crate::security::HashError> + Send + 'static,
) -> Result<T, HttpError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| internal_error())?
        .map_err(|_| internal_error())
}

/// `session.delete(user)` and `commit`: `User.items` has `cascade_delete=True`, so SQLAlchemy
/// deletes the user's items before the user, in one transaction.
pub async fn delete_user(db: &PgPool, id: Uuid) -> Result<(), HttpError> {
    let mut tx = db.begin().await.map_err(|_| internal_error())?;
    sqlx::query("DELETE FROM item WHERE owner_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|_| internal_error())?;
    sqlx::query(r#"DELETE FROM "user" WHERE id = $1"#)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|_| internal_error())?;
    tx.commit().await.map_err(|_| internal_error())
}

/// A row of the `item` table.
#[derive(sqlx::FromRow)]
pub struct Item {
    pub id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub owner_id: Uuid,
    pub created_at: Option<DateTime<Utc>>,
}

impl Item {
    /// `ItemPublic.model_validate(item)`.
    pub fn public(&self) -> ItemPublic {
        ItemPublic {
            title: self.title.clone(),
            description: self.description.clone(),
            id: self.id.to_string(),
            owner_id: self.owner_id.to_string(),
            created_at: self.created_at.as_ref().map(iso_datetime),
        }
    }
}

/// `session.get(Item, id)`: the item with this id, if any.
pub async fn get_item(db: &PgPool, id: Uuid) -> Result<Option<Item>, HttpError> {
    sqlx::query_as::<_, Item>(
        "SELECT id, title, description, owner_id, created_at FROM item WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(db)
    .await
    .map_err(|_| internal_error())
}

/// `session.delete(item)` and `commit`.
pub async fn delete_item(db: &PgPool, id: Uuid) -> Result<(), HttpError> {
    sqlx::query("DELETE FROM item WHERE id = $1")
        .bind(id)
        .execute(db)
        .await
        .map(|_| ())
        .map_err(|_| internal_error())
}

/// `Item.model_validate(item_in, update={"owner_id": ...})`, `add`, `commit` and `refresh`:
/// inserts the item with a new `uuid4` id and `created_at` now (UTC), and returns the stored row.
pub async fn create_item(
    db: &PgPool,
    title: &str,
    description: Option<&str>,
    owner_id: Uuid,
) -> Result<Item, HttpError> {
    sqlx::query_as::<_, Item>(
        "INSERT INTO item (id, title, description, owner_id, created_at)
         VALUES ($1, $2, $3, $4, $5)
         RETURNING id, title, description, owner_id, created_at",
    )
    .bind(Uuid::new_v4())
    .bind(title)
    .bind(description)
    .bind(owner_id)
    .bind(Utc::now())
    .fetch_one(db)
    .await
    .map_err(|_| internal_error())
}

/// `item.sqlmodel_update(item_in.model_dump(exclude_unset=True))`, `commit` and `refresh` for the
/// fields that were set: the outer `Option` is whether a field is set, the inner its new value (a
/// `null` title breaks the column's NOT NULL constraint, an `IntegrityError` FastAPI answers with 500).
pub async fn update_item(
    db: &PgPool,
    id: Uuid,
    title: Option<Option<&str>>,
    description: Option<Option<&str>>,
) -> Result<Item, HttpError> {
    sqlx::query_as::<_, Item>(
        "UPDATE item
         SET title = CASE WHEN $2 THEN $3 ELSE title END,
             description = CASE WHEN $4 THEN $5 ELSE description END
         WHERE id = $1
         RETURNING id, title, description, owner_id, created_at",
    )
    .bind(id)
    .bind(title.is_some())
    .bind(title.flatten())
    .bind(description.is_some())
    .bind(description.flatten())
    .fetch_one(db)
    .await
    .map_err(|_| internal_error())
}

/// `select(func.count()).select_from(Item)`, restricted to one owner when given.
pub async fn count_items(db: &PgPool, owner_id: Option<Uuid>) -> Result<i64, HttpError> {
    sqlx::query_scalar("SELECT count(*) FROM item WHERE $1::uuid IS NULL OR owner_id = $1")
        .bind(owner_id)
        .fetch_one(db)
        .await
        .map_err(|_| internal_error())
}

/// One page of items, newest first, restricted to one owner when given. PostgreSQL rejects a
/// negative offset or limit, a database error (500) as in the FastAPI app.
pub async fn get_items(
    db: &PgPool,
    owner_id: Option<Uuid>,
    skip: i64,
    limit: i64,
) -> Result<Vec<Item>, HttpError> {
    sqlx::query_as::<_, Item>(
        "SELECT id, title, description, owner_id, created_at FROM item
         WHERE $1::uuid IS NULL OR owner_id = $1
         ORDER BY created_at DESC LIMIT $2 OFFSET $3",
    )
    .bind(owner_id)
    .bind(limit)
    .bind(skip)
    .fetch_all(db)
    .await
    .map_err(|_| internal_error())
}
