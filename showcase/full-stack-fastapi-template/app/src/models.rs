//! Request and response types ported from the FastAPI app's models and parameters.
#![allow(dead_code)]

use garde::Validate;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Validate, JsonSchema)]
pub struct LoginAccessTokenForm {
    #[garde(inner(pattern(r#"^password$"#)))]
    #[schemars(pattern(r#"^password$"#))]
    pub grant_type: Option<String>,
    #[garde(skip)]
    pub username: String,
    #[garde(skip)]
    pub password: String,
    #[serde(default)]
    #[garde(skip)]
    pub scope: String,
    #[garde(skip)]
    pub client_id: Option<String>,
    #[garde(skip)]
    pub client_secret: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Token {
    pub access_token: String,
    pub token_type: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct UserPublic {
    pub email: String,
    pub is_active: bool,
    pub is_superuser: bool,
    pub full_name: Option<String>,
    pub id: String,
    pub created_at: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Message {
    pub message: String,
}

#[derive(Debug, Deserialize, Validate, JsonSchema)]
pub struct NewPassword {
    #[garde(skip)]
    pub token: String,
    #[garde(length(chars, min = 8, max = 128))]
    pub new_password: String,
}

#[derive(Debug, Deserialize, Validate, JsonSchema)]
pub struct ReadUsersQuery {
    #[serde(default)]
    #[garde(skip)]
    pub skip: i64,
    #[serde(default = "read_users_query_limit_default")]
    #[garde(skip)]
    pub limit: i64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct UsersPublic {
    pub data: Vec<UserPublic>,
    pub count: i64,
}

#[derive(Debug, Deserialize, Validate, JsonSchema)]
pub struct UserCreate {
    #[garde(length(chars, max = 255), email)]
    pub email: String,
    #[serde(default = "user_create_is_active_default")]
    #[garde(skip)]
    pub is_active: bool,
    #[serde(default)]
    #[garde(skip)]
    pub is_superuser: bool,
    #[garde(inner(length(chars, max = 255)))]
    #[schemars(length(max = 255))]
    pub full_name: Option<String>,
    #[garde(length(chars, min = 8, max = 128))]
    pub password: String,
}

/// The outer `Option` is `None` when the field is absent (pydantic's "unset", left out of
/// `model_dump(exclude_unset=True)`), the inner one `None` when it is `null`.
#[derive(Debug, Deserialize, Validate, JsonSchema)]
pub struct UserUpdateMe {
    #[serde(default, deserialize_with = "present")]
    #[garde(inner(inner(length(chars, max = 255))))]
    #[schemars(with = "Option<String>", length(max = 255))]
    pub full_name: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[garde(inner(inner(length(chars, max = 255), email)))]
    #[schemars(with = "Option<String>", length(max = 255))]
    pub email: Option<Option<String>>,
}

/// A field that is in the body, `null` or not: `Some` of its value.
fn present<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Deserialize, Validate, JsonSchema)]
pub struct UpdatePassword {
    #[garde(length(chars, min = 8, max = 128))]
    pub current_password: String,
    #[garde(length(chars, min = 8, max = 128))]
    pub new_password: String,
}

#[derive(Debug, Deserialize, Validate, JsonSchema)]
pub struct UserRegister {
    #[garde(length(chars, max = 255), email)]
    pub email: String,
    #[garde(length(chars, min = 8, max = 128))]
    pub password: String,
    #[garde(inner(length(chars, max = 255)))]
    #[schemars(length(max = 255))]
    pub full_name: Option<String>,
}

/// Outer `Option`: whether the field is in the body (set); inner: its value, `None` for `null`.
#[derive(Debug, Deserialize, Validate, JsonSchema)]
pub struct UserUpdate {
    #[serde(default, deserialize_with = "present")]
    #[garde(inner(inner(length(chars, max = 255), email)))]
    #[schemars(with = "Option<String>", length(max = 255))]
    pub email: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[garde(skip)]
    #[schemars(with = "Option<bool>")]
    pub is_active: Option<Option<bool>>,
    #[serde(default, deserialize_with = "present")]
    #[garde(skip)]
    #[schemars(with = "Option<bool>")]
    pub is_superuser: Option<Option<bool>>,
    #[serde(default, deserialize_with = "present")]
    #[garde(inner(inner(length(chars, max = 255))))]
    #[schemars(with = "Option<String>", length(max = 255))]
    pub full_name: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[garde(inner(inner(length(chars, min = 8, max = 128))))]
    #[schemars(with = "Option<String>", length(min = 8, max = 128))]
    pub password: Option<Option<String>>,
}

#[derive(Debug, Deserialize, Validate, JsonSchema)]
pub struct TestEmailQuery {
    #[garde(email)]
    pub email_to: String,
}

#[derive(Debug, Deserialize, Validate, JsonSchema)]
pub struct ReadItemsQuery {
    #[serde(default)]
    #[garde(skip)]
    pub skip: i64,
    #[serde(default = "read_items_query_limit_default")]
    #[garde(skip)]
    pub limit: i64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ItemsPublic {
    pub data: Vec<ItemPublic>,
    pub count: i64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ItemPublic {
    pub title: String,
    pub description: Option<String>,
    pub id: String,
    pub owner_id: String,
    pub created_at: Option<String>,
}

#[derive(Debug, Deserialize, Validate, JsonSchema)]
pub struct ItemCreate {
    #[garde(length(chars, min = 1, max = 255))]
    pub title: String,
    #[garde(inner(length(chars, max = 255)))]
    #[schemars(length(max = 255))]
    pub description: Option<String>,
}

/// Outer `Option`: whether the field is in the body (set); inner: its value, `None` for `null`.
#[derive(Debug, Deserialize, Validate, JsonSchema)]
pub struct ItemUpdate {
    #[serde(default, deserialize_with = "present")]
    #[garde(inner(inner(length(chars, min = 1, max = 255))))]
    #[schemars(with = "Option<String>", length(min = 1, max = 255))]
    pub title: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    #[garde(inner(inner(length(chars, max = 255))))]
    #[schemars(with = "Option<String>", length(max = 255))]
    pub description: Option<Option<String>>,
}

#[derive(Debug, Deserialize, Validate, JsonSchema)]
pub struct PrivateUserCreate {
    #[garde(skip)]
    pub email: String,
    #[garde(skip)]
    pub password: String,
    #[garde(skip)]
    pub full_name: String,
    #[serde(default)]
    #[garde(skip)]
    pub is_verified: bool,
}

fn token_token_type_default() -> String {
    "bearer".into()
}

fn user_public_is_active_default() -> bool {
    true
}

fn read_users_query_limit_default() -> i64 {
    100
}

fn user_create_is_active_default() -> bool {
    true
}

fn read_items_query_limit_default() -> i64 {
    100
}
