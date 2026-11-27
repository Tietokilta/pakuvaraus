use axum::{
    Json,
    extract::{Path, State},
    http::HeaderMap,
};
use icalendar::EventLike;
use reqwest::header::CONTENT_TYPE;
use serde::Serialize;

use crate::{
    auth::auth_session::AuthenticatedSession,
    error::{AppError, AppResult},
    reservation::{self, types::EditKey},
    state::app_state::AppState,
    user,
};

pub async fn admin_ical(
    State(state): State<AppState>,
    Path(ical_path): Path<String>,
) -> AppResult<(HeaderMap, String)> {
    match EditKey::parse(&ical_path) {
        None => Err(AppError::Unauthorized),
        Some(key) => {
            match user::get_users_db::get_user_by_ical_magic_key(&state.db.pool, key.hash()).await?
            {
                None => Err(AppError::Unauthorized),
                Some(_user) => {
                    let reservations =
                        reservation::get_reservations_db::get_reservations(&state.db.pool).await?;

                    let mut calendar = icalendar::Calendar::new();

                    for reservation in &reservations {
                        let event = icalendar::Event::with_uid(&reservation.id.to_string())
                            .starts(reservation.start_time)
                            .ends(reservation.end_time)
                            .done();
                        calendar.push(event);
                    }

                    let body = calendar.done().to_string();

                    let mut headers = HeaderMap::new();
                    headers.insert(CONTENT_TYPE, "text/calendar".parse().unwrap());
                    Ok((headers, body))
                }
            }
        }
    }
}

#[derive(Serialize)]
pub struct GeneratedKey {
    key: String,
}

pub async fn admin_ical_generate_key(
    auth_session: AuthenticatedSession,
    State(state): State<AppState>,
) -> AppResult<Json<GeneratedKey>> {
    let key = EditKey::new();

    user::add_user_db::set_ical_magic_key_for_user(
        &state.db.pool,
        &auth_session.user.username,
        key.hash(),
    )
    .await?;

    Ok(Json(GeneratedKey {
        key: key.as_str().to_owned(),
    }))
}
