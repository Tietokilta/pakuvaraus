use anyhow::anyhow;
use axum::{
    extract::{FromRef, FromRequestParts},
    http::request::Parts,
    response::{IntoResponse, Response},
};
use axum_login::AuthSession;
use std::marker::PhantomData;
use tracing::info;

use crate::{
    auth::login_redirect::LoginRedirect, error::AppError, state::app_state::AppState,
    user::types::User,
};

pub struct AdminCap<'s> {
    _session: PhantomData<&'s AuthenticatedSession>,
}

impl AdminCap<'static> {
    /// Only for other ways of proving a request is an admin's, inside `auth`
    pub(in crate::auth) const fn without_session() -> Self {
        AdminCap {
            _session: PhantomData,
        }
    }

    #[cfg(any(test, feature = "test-utils"))]
    pub const fn for_test() -> Self {
        AdminCap {
            _session: PhantomData,
        }
    }
}

pub struct AuthenticatedSession {
    pub session: AuthSession<AppState>,
    pub user: User,
}

impl<T> FromRequestParts<T> for AuthenticatedSession
where
    T: Send + Sync,
    AppState: FromRef<T>,
{
    type Rejection = Response;
    async fn from_request_parts(parts: &mut Parts, state: &T) -> Result<Self, Response> {
        let session: AuthSession<AppState> =
            AuthSession::<AppState>::from_request_parts(parts, state)
                .await
                .map_err(|_| {
                    AppError::Anyhow(anyhow!("failed to build authsession from request"))
                        .into_response()
                })?;

        info!("Validate user");
        if let Some(user) = session.user.clone() {
            info!("Validated");
            return Ok(Self { session, user });
        }
        info!("Validation failed");
        Err(LoginRedirect.into_response())
    }
}

impl AuthenticatedSession {
    pub const fn admin_cap(&self) -> AdminCap<'_> {
        AdminCap {
            _session: PhantomData,
        }
    }
}
