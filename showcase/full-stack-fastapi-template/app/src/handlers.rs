//! One handler per FastAPI route. Each answers 501 until its logic is ported (see PORTING.md);
//! under `fastapi2vetted serve` those requests are answered by the FastAPI app instead.
#![allow(unused_variables)]

use axum::{
    extract::State,
    http::StatusCode,
    response::{Html, IntoResponse, Response},
};
use vetted::{Form, HttpError, Json, Path, Query, delete, get, patch, post, put};

use crate::models::{
    ItemCreate, ItemPublic, ItemUpdate, ItemsPublic, LoginAccessTokenForm, Message, NewPassword,
    PrivateUserCreate, ReadItemsQuery, ReadUsersQuery, TestEmailQuery, Token, UpdatePassword,
    UserCreate, UserPublic, UserRegister, UserUpdate, UserUpdateMe, UsersPublic,
};
use crate::crud;
use crate::deps::{CurrentSuperuser, CurrentUser};
use crate::params::PathUuid;
use crate::security;
use crate::state::AppState;
use crate::utils;

/// `POST /api/v1/login/access-token`
#[post("/api/v1/login/access-token", responses(400 = "Inactive user"))]
pub async fn login_access_token(
    State(state): State<AppState>,
    Form(form): Form<LoginAccessTokenForm>,
) -> Result<Json<Token>, HttpError> {
    let user = crud::authenticate(&state.db, &form.username, &form.password)
        .await?
        .ok_or_else(|| HttpError::new(StatusCode::BAD_REQUEST, "Incorrect email or password"))?;
    if !user.is_active {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, "Inactive user"));
    }
    let access_token = security::create_access_token(
        &user.id.to_string(),
        state.settings.access_token_expire_minutes,
        &state.settings.secret_key,
    )
    .map_err(|_| crud::internal_error())?;
    Ok(Json(Token {
        access_token,
        token_type: "bearer".into(),
    }))
}

/// `POST /api/v1/login/test-token`
#[post("/api/v1/login/test-token", responses(400 = "Inactive user", 403 = "Could not validate credentials", 404 = "User not found"))]
pub async fn test_token(CurrentUser(current_user): CurrentUser) -> Result<Json<UserPublic>, HttpError> {
    Ok(Json(current_user.public()))
}

/// `POST /api/v1/password-recovery/{email}`
#[post("/api/v1/password-recovery/{email}")]
pub async fn recover_password(
    State(state): State<AppState>,
    Path(email): Path<String>,
) -> Result<Json<Message>, HttpError> {
    let settings = &state.settings;
    let user = crud::get_user_by_email(&state.db, &email).await?;

    // Always the same answer, so the response does not reveal which emails are registered;
    // the email goes out only when the user exists.
    if let Some(user) = user {
        let password_reset_token = utils::generate_password_reset_token(settings, &email)?;
        let email_data = utils::generate_reset_password_email(
            settings,
            &user.email,
            &email,
            &password_reset_token,
        );
        utils::send_email(
            settings,
            &user.email,
            &email_data.subject,
            &email_data.html_content,
        )
        .await?;
    }
    Ok(Json(Message {
        message: "If that email is registered, we sent a password recovery link".into(),
    }))
}

/// `POST /api/v1/reset-password/`
#[post("/api/v1/reset-password/", responses(400 = "Inactive user"))]
pub async fn reset_password(
    State(state): State<AppState>,
    Json(body): Json<NewPassword>,
) -> Result<Json<Message>, HttpError> {
    let invalid_token = || HttpError::new(StatusCode::BAD_REQUEST, "Invalid token");
    let email = utils::verify_password_reset_token(&state.settings, &body.token)?
        .filter(|email| !email.is_empty())
        .ok_or_else(invalid_token)?;
    // An unknown user gets the same answer as a bad token, so it does not reveal who exists.
    let mut user = crud::get_user_by_email(&state.db, &email)
        .await?
        .ok_or_else(invalid_token)?;
    if !user.is_active {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, "Inactive user"));
    }
    crud::update_password(&state.db, &mut user, &body.new_password).await?;
    Ok(Json(Message {
        message: "Password updated successfully".into(),
    }))
}

/// `POST /api/v1/password-recovery-html-content/{email}`
#[post("/api/v1/password-recovery-html-content/{email}", responses(400 = "Inactive user", 403 = "The user doesn't have enough privileges", 404 = "The user with this username does not exist in the system."))]
pub async fn recover_password_html_content(
    State(state): State<AppState>,
    CurrentSuperuser(_current_user): CurrentSuperuser,
    Path(email): Path<String>,
) -> Result<Response, HttpError> {
    let settings = &state.settings;
    let user = crud::get_user_by_email(&state.db, &email)
        .await?
        .ok_or_else(|| {
            HttpError::new(
                StatusCode::NOT_FOUND,
                "The user with this username does not exist in the system.",
            )
        })?;
    let password_reset_token = utils::generate_password_reset_token(settings, &email)?;
    let email_data =
        utils::generate_reset_password_email(settings, &user.email, &email, &password_reset_token);
    // FastAPI also sets a header named `subject:` to the subject. A colon is not allowed in a
    // header name (uvicorn refuses to send it), so the http crate cannot carry it either.
    Ok(Html(email_data.html_content).into_response())
}

/// `GET /api/v1/users/`
#[get("/api/v1/users/", responses(400 = "Inactive user", 403 = "The user doesn't have enough privileges", 404 = "User not found"))]
pub async fn read_users(
    State(state): State<AppState>,
    CurrentSuperuser(_current_user): CurrentSuperuser,
    Query(query): Query<ReadUsersQuery>,
) -> Result<Json<UsersPublic>, HttpError> {
    let count = crud::count_users(&state.db).await?;
    let users = crud::get_users(&state.db, query.skip, query.limit).await?;
    Ok(Json(UsersPublic {
        data: users.iter().map(crud::User::public).collect(),
        count,
    }))
}

/// `POST /api/v1/users/`
#[post("/api/v1/users/", responses(400 = "The user with this email already exists in the system.", 403 = "The user doesn't have enough privileges", 404 = "User not found"))]
pub async fn create_user(
    State(state): State<AppState>,
    CurrentSuperuser(_current_user): CurrentSuperuser,
    Json(user_in): Json<UserCreate>,
) -> Result<Json<UserPublic>, HttpError> {
    let settings = &state.settings;
    // `EmailStr` hands the handler the normalized address.
    let email = utils::normalize_email(&user_in.email);
    if crud::get_user_by_email(&state.db, &email).await?.is_some() {
        return Err(HttpError::new(
            StatusCode::BAD_REQUEST,
            "The user with this email already exists in the system.",
        ));
    }
    let user = crud::create_user(
        &state.db,
        &email,
        &user_in.password,
        user_in.full_name.as_deref(),
        user_in.is_active,
        user_in.is_superuser,
    )
    .await?;
    if settings.emails_enabled() && !email.is_empty() {
        let email_data =
            utils::generate_new_account_email(settings, &email, &email, &user_in.password);
        utils::send_email(settings, &email, &email_data.subject, &email_data.html_content).await?;
    }
    Ok(Json(user.public()))
}

/// `PATCH /api/v1/users/me`
#[patch("/api/v1/users/me", responses(400 = "Inactive user", 403 = "Could not validate credentials", 404 = "User not found", 409 = "User with this email already exists"))]
pub async fn update_user_me(
    State(state): State<AppState>,
    CurrentUser(current_user): CurrentUser,
    Json(user_in): Json<UserUpdateMe>,
) -> Result<Json<UserPublic>, HttpError> {
    // `EmailStr` hands the handler the normalized address, and it is never empty.
    let email = user_in
        .email
        .map(|email| email.map(|email| utils::normalize_email(&email)));
    if let Some(Some(email)) = &email {
        let existing_user = crud::get_user_by_email(&state.db, email).await?;
        if existing_user.is_some_and(|existing_user| existing_user.id != current_user.id) {
            return Err(HttpError::new(
                StatusCode::CONFLICT,
                "User with this email already exists",
            ));
        }
    }
    let user = crud::update_user_fields(
        &state.db,
        current_user.id,
        user_in.full_name.as_ref().map(Option::as_deref),
        email.as_ref().map(Option::as_deref),
    )
    .await?;
    Ok(Json(user.public()))
}

/// `PATCH /api/v1/users/me/password`
#[patch("/api/v1/users/me/password", responses(400 = "New password cannot be the same as the current one", 403 = "Could not validate credentials", 404 = "User not found"))]
pub async fn update_password_me(
    State(state): State<AppState>,
    CurrentUser(mut current_user): CurrentUser,
    Json(body): Json<UpdatePassword>,
) -> Result<Json<Message>, HttpError> {
    if !crud::password_matches(&body.current_password, &current_user.hashed_password).await? {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, "Incorrect password"));
    }
    if body.current_password == body.new_password {
        return Err(HttpError::new(
            StatusCode::BAD_REQUEST,
            "New password cannot be the same as the current one",
        ));
    }
    crud::update_password(&state.db, &mut current_user, &body.new_password).await?;
    Ok(Json(Message {
        message: "Password updated successfully".into(),
    }))
}

/// `GET /api/v1/users/me`
#[get("/api/v1/users/me", responses(400 = "Inactive user", 403 = "Could not validate credentials", 404 = "User not found"))]
pub async fn read_user_me(CurrentUser(current_user): CurrentUser) -> Result<Json<UserPublic>, HttpError> {
    Ok(Json(current_user.public()))
}

/// `DELETE /api/v1/users/me`
#[delete("/api/v1/users/me", responses(400 = "Inactive user", 403 = "Super users are not allowed to delete themselves", 404 = "User not found"))]
pub async fn delete_user_me(
    State(state): State<AppState>,
    CurrentUser(current_user): CurrentUser,
) -> Result<Json<Message>, HttpError> {
    if current_user.is_superuser {
        return Err(HttpError::new(
            StatusCode::FORBIDDEN,
            "Super users are not allowed to delete themselves",
        ));
    }
    crud::delete_user(&state.db, current_user.id).await?;
    Ok(Json(Message {
        message: "User deleted successfully".into(),
    }))
}

/// `POST /api/v1/users/signup`
#[post("/api/v1/users/signup", responses(400 = "The user with this email already exists in the system"))]
pub async fn register_user(
    State(state): State<AppState>,
    Json(user_in): Json<UserRegister>,
) -> Result<Json<UserPublic>, HttpError> {
    // `EmailStr` hands the handler the normalized address.
    let email = utils::normalize_email(&user_in.email);
    if crud::get_user_by_email(&state.db, &email).await?.is_some() {
        return Err(HttpError::new(
            StatusCode::BAD_REQUEST,
            "The user with this email already exists in the system",
        ));
    }
    // `UserCreate.model_validate(user_in)`: `is_active` and `is_superuser` take their defaults.
    let user = crud::create_user(
        &state.db,
        &email,
        &user_in.password,
        user_in.full_name.as_deref(),
        true,
        false,
    )
    .await?;
    Ok(Json(user.public()))
}

/// `GET /api/v1/users/{user_id}`
#[get("/api/v1/users/{user_id}", responses(400 = "Inactive user", 403 = "The user doesn't have enough privileges", 404 = "User not found"))]
pub async fn read_user_by_id(
    State(state): State<AppState>,
    CurrentUser(current_user): CurrentUser,
    PathUuid(user_id): PathUuid,
) -> Result<Json<UserPublic>, HttpError> {
    let user = crud::get_user(&state.db, Some(&user_id.to_string())).await?;
    // `user == current_user`: the session's identity map hands back the same object.
    if user.as_ref().is_some_and(|user| user.id == current_user.id) {
        return Ok(Json(current_user.public()));
    }
    if !current_user.is_superuser {
        return Err(HttpError::new(
            StatusCode::FORBIDDEN,
            "The user doesn't have enough privileges",
        ));
    }
    let user = user.ok_or_else(|| HttpError::new(StatusCode::NOT_FOUND, "User not found"))?;
    Ok(Json(user.public()))
}

/// `PATCH /api/v1/users/{user_id}`
#[patch("/api/v1/users/{user_id}", responses(400 = "Inactive user", 403 = "The user doesn't have enough privileges", 404 = "The user with this id does not exist in the system", 409 = "User with this email already exists"))]
pub async fn update_user(
    State(state): State<AppState>,
    CurrentSuperuser(_current_user): CurrentSuperuser,
    PathUuid(user_id): PathUuid,
    Json(user_in): Json<UserUpdate>,
) -> Result<Json<UserPublic>, HttpError> {
    let db_user = crud::get_user(&state.db, Some(&user_id.to_string()))
        .await?
        .ok_or_else(|| {
            HttpError::new(
                StatusCode::NOT_FOUND,
                "The user with this id does not exist in the system",
            )
        })?;
    // `EmailStr` hands the handler the normalized address, and it is never empty.
    let email = user_in
        .email
        .map(|email| email.map(|email| utils::normalize_email(&email)));
    if let Some(Some(email)) = &email {
        let existing_user = crud::get_user_by_email(&state.db, email).await?;
        if existing_user.is_some_and(|existing_user| existing_user.id != user_id) {
            return Err(HttpError::new(
                StatusCode::CONFLICT,
                "User with this email already exists",
            ));
        }
    }
    let user = crud::update_user(
        &state.db,
        db_user.id,
        crud::UserChanges {
            email: email.as_ref().map(Option::as_deref),
            is_active: user_in.is_active,
            is_superuser: user_in.is_superuser,
            full_name: user_in.full_name.as_ref().map(Option::as_deref),
            password: user_in.password.as_ref().map(Option::as_deref),
        },
    )
    .await?;
    Ok(Json(user.public()))
}

/// `DELETE /api/v1/users/{user_id}`
#[delete("/api/v1/users/{user_id}", responses(400 = "Inactive user", 403 = "Super users are not allowed to delete themselves", 404 = "User not found"))]
pub async fn delete_user(
    State(state): State<AppState>,
    CurrentSuperuser(current_user): CurrentSuperuser,
    PathUuid(user_id): PathUuid,
) -> Result<Json<Message>, HttpError> {
    let user = crud::get_user(&state.db, Some(&user_id.to_string()))
        .await?
        .ok_or_else(|| HttpError::new(StatusCode::NOT_FOUND, "User not found"))?;
    // `user == current_user`: the session's identity map hands back the same object.
    if user.id == current_user.id {
        return Err(HttpError::new(
            StatusCode::FORBIDDEN,
            "Super users are not allowed to delete themselves",
        ));
    }
    // `delete(Item).where(owner_id == user_id)`, `session.delete(user)` and `commit`.
    crud::delete_user(&state.db, user.id).await?;
    Ok(Json(Message {
        message: "User deleted successfully".into(),
    }))
}

/// `POST /api/v1/utils/test-email/`
#[post("/api/v1/utils/test-email/", responses(400 = "Inactive user", 403 = "The user doesn't have enough privileges", 404 = "User not found"))]
pub async fn test_email(
    State(state): State<AppState>,
    CurrentSuperuser(_current_user): CurrentSuperuser,
    Query(query): Query<TestEmailQuery>,
) -> Result<Response, HttpError> {
    let settings = &state.settings;
    // `EmailStr` hands the handler the normalized address.
    let email_to = utils::normalize_email(&query.email_to);
    let email_data = utils::generate_test_email(settings, &email_to);
    utils::send_email(settings, &email_to, &email_data.subject, &email_data.html_content).await?;
    Ok((
        StatusCode::CREATED,
        Json(Message {
            message: "Test email sent".into(),
        }),
    )
        .into_response())
}

/// `GET /api/v1/utils/health-check/`
#[get("/api/v1/utils/health-check/")]
pub async fn health_check() -> Result<Json<bool>, HttpError> {
    Ok(Json(true))
}

/// `GET /api/v1/items/`
#[get("/api/v1/items/", responses(400 = "Inactive user", 403 = "Could not validate credentials", 404 = "User not found"))]
pub async fn read_items(
    State(state): State<AppState>,
    CurrentUser(current_user): CurrentUser,
    Query(query): Query<ReadItemsQuery>,
) -> Result<Json<ItemsPublic>, HttpError> {
    // A superuser sees every item, anyone else only their own.
    let owner_id = (!current_user.is_superuser).then_some(current_user.id);
    let count = crud::count_items(&state.db, owner_id).await?;
    let items = crud::get_items(&state.db, owner_id, query.skip, query.limit).await?;
    Ok(Json(ItemsPublic {
        data: items.iter().map(crud::Item::public).collect(),
        count,
    }))
}

/// `GET /api/v1/items/{id}`
#[get("/api/v1/items/{id}", responses(400 = "Inactive user", 403 = "Not enough permissions", 404 = "Item not found"))]
pub async fn read_item(
    State(state): State<AppState>,
    CurrentUser(current_user): CurrentUser,
    PathUuid(id): PathUuid,
) -> Result<Json<ItemPublic>, HttpError> {
    let item = crud::get_item(&state.db, id)
        .await?
        .ok_or_else(|| HttpError::new(StatusCode::NOT_FOUND, "Item not found"))?;
    if !current_user.is_superuser && item.owner_id != current_user.id {
        return Err(HttpError::new(StatusCode::FORBIDDEN, "Not enough permissions"));
    }
    Ok(Json(item.public()))
}

/// `POST /api/v1/items/`
#[post("/api/v1/items/", responses(400 = "Inactive user", 403 = "Could not validate credentials", 404 = "User not found"))]
pub async fn create_item(
    State(state): State<AppState>,
    CurrentUser(current_user): CurrentUser,
    Json(item_in): Json<ItemCreate>,
) -> Result<Json<ItemPublic>, HttpError> {
    let item = crud::create_item(
        &state.db,
        &item_in.title,
        item_in.description.as_deref(),
        current_user.id,
    )
    .await?;
    Ok(Json(item.public()))
}

/// `PUT /api/v1/items/{id}`
#[put("/api/v1/items/{id}", responses(400 = "Inactive user", 403 = "Not enough permissions", 404 = "Item not found"))]
pub async fn update_item(
    State(state): State<AppState>,
    CurrentUser(current_user): CurrentUser,
    PathUuid(id): PathUuid,
    Json(item_in): Json<ItemUpdate>,
) -> Result<Json<ItemPublic>, HttpError> {
    let item = crud::get_item(&state.db, id)
        .await?
        .ok_or_else(|| HttpError::new(StatusCode::NOT_FOUND, "Item not found"))?;
    if !current_user.is_superuser && item.owner_id != current_user.id {
        return Err(HttpError::new(StatusCode::FORBIDDEN, "Not enough permissions"));
    }
    let item = crud::update_item(
        &state.db,
        item.id,
        item_in.title.as_ref().map(Option::as_deref),
        item_in.description.as_ref().map(Option::as_deref),
    )
    .await?;
    Ok(Json(item.public()))
}

/// `DELETE /api/v1/items/{id}`
#[delete("/api/v1/items/{id}", responses(400 = "Inactive user", 403 = "Not enough permissions", 404 = "Item not found"))]
pub async fn delete_item(
    State(state): State<AppState>,
    CurrentUser(current_user): CurrentUser,
    PathUuid(id): PathUuid,
) -> Result<Json<Message>, HttpError> {
    let item = crud::get_item(&state.db, id)
        .await?
        .ok_or_else(|| HttpError::new(StatusCode::NOT_FOUND, "Item not found"))?;
    if !current_user.is_superuser && item.owner_id != current_user.id {
        return Err(HttpError::new(StatusCode::FORBIDDEN, "Not enough permissions"));
    }
    crud::delete_item(&state.db, item.id).await?;
    Ok(Json(Message {
        message: "Item deleted successfully".into(),
    }))
}

/// `POST /api/v1/private/users/`
#[post("/api/v1/private/users/")]
pub async fn create_user_2(
    State(state): State<AppState>,
    Json(user_in): Json<PrivateUserCreate>,
) -> Result<Json<UserPublic>, HttpError> {
    // `User(...)` skips validation: the email is stored as sent, `is_active` and `is_superuser`
    // take their defaults, and a duplicate email breaks the unique index (500).
    let user = crud::create_user(
        &state.db,
        &user_in.email,
        &user_in.password,
        Some(&user_in.full_name),
        true,
        false,
    )
    .await?;
    // `response_model=UserPublic` validates the committed row: an email that is not an
    // `EmailStr` fails response validation (500, the row stays), a valid one is normalized.
    if garde::rules::email::parse_email(&user.email).is_err() {
        return Err(crud::internal_error());
    }
    let mut public = user.public();
    public.email = utils::normalize_email(&user.email);
    if public.email.chars().count() > 255 {
        return Err(crud::internal_error());
    }
    Ok(Json(public))
}
