use askama::Template;
use axum::{
    http::{HeaderName, header},
    response::Html,
};
use tracing::info;

use crate::{
    auth::auth_session::AuthenticatedSession,
    calendar::admin_feed_path,
    error::{AppError, AppResult},
    reservation::types::EditKey,
    user::calendar_token_db::set_calendar_token,
};

#[derive(Template)]
#[template(path = "calendar_link.html")]
struct CalendarLinkTemplate {
    url: String,
}

/// Creates a new private calendar feed URL for the admin, revoking their old
/// one. Only its hash is stored, so this page is the only time it is shown.
pub async fn create_calendar_link(
    auth_session: AuthenticatedSession,
) -> AppResult<([(HeaderName, &'static str); 1], Html<String>)> {
    let state = &auth_session.session.backend;
    let token = EditKey::new();
    let user = &auth_session.user;
    // Fails when the password changed or the admin was deleted since login
    set_calendar_token(&state.db.pool, user.id, &user.password, &token.hash())
        .await?
        .ok_or(AppError::InvalidCredentials)?;
    info!("New calendar link for {}", auth_session.user.username);

    let url = format!(
        "{}{}",
        state.config.base_url.trim_end_matches('/'),
        admin_feed_path(&token)
    );
    // The page holds the secret, so no cache may keep it
    Ok((
        [(header::CACHE_CONTROL, "private, no-store")],
        Html(CalendarLinkTemplate { url }.render()?),
    ))
}
