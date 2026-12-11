//! Dependencies from `app.api.deps`.

use axum::{
    extract::FromRequestParts,
    http::{StatusCode, request::Parts},
    response::{IntoResponse, Response},
};
use vetted::{HttpError, OperationInput};

use crate::crud::{self, User};
use crate::security::{self, TokenCredential};
use crate::state::AppState;

/// `CurrentUser` (`get_current_user`): the active user the bearer token names.
pub struct CurrentUser(pub User);

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Response> {
        let TokenCredential(token) = TokenCredential::from_request_parts(parts, state).await?;
        let sub = security::decode_access_token(&token, &state.settings.secret_key).map_err(|_| {
            HttpError::new(StatusCode::FORBIDDEN, "Could not validate credentials").into_response()
        })?;
        let user = crud::get_user(&state.db, sub.as_deref())
            .await
            .map_err(IntoResponse::into_response)?
            .ok_or_else(|| {
                HttpError::new(StatusCode::NOT_FOUND, "User not found").into_response()
            })?;
        if !user.is_active {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Inactive user").into_response());
        }
        Ok(Self(user))
    }
}

impl OperationInput for CurrentUser {}

/// `get_current_active_superuser`: the current user, refused unless a superuser.
pub struct CurrentSuperuser(pub User);

impl FromRequestParts<AppState> for CurrentSuperuser {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Response> {
        let CurrentUser(user) = CurrentUser::from_request_parts(parts, state).await?;
        if !user.is_superuser {
            return Err(HttpError::new(
                StatusCode::FORBIDDEN,
                "The user doesn't have enough privileges",
            )
            .into_response());
        }
        Ok(Self(user))
    }
}

impl OperationInput for CurrentSuperuser {}
