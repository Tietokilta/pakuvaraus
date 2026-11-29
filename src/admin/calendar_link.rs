use askama::Template;
use axum::response::Html;
use tracing::info;

use crate::{
    auth::auth_session::AuthenticatedSession, calendar::admin_feed_path, error::AppResult,
    reservation::types::EditKey, user::calendar_token_db::set_calendar_token,
};

#[derive(Template)]
#[template(path = "calendar_link.html")]
struct CalendarLinkTemplate {
    url: String,
}

/// Creates a new private calendar feed URL for the admin, revoking their old
/// one. Only its hash is stored, so this page is the only time it is shown.
pub async fn create_calendar_link(auth_session: AuthenticatedSession) -> AppResult<Html<String>> {
    let state = &auth_session.session.backend;
    let token = EditKey::new();
    set_calendar_token(&state.db.pool, auth_session.user.id, &token.hash()).await?;
    info!("New calendar link for {}", auth_session.user.username);

    let url = format!(
        "{}{}",
        state.config.base_url.trim_end_matches('/'),
        admin_feed_path(&token)
    );
    Ok(Html(CalendarLinkTemplate { url }.render()?))
}
