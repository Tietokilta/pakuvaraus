use askama::Template;
use axum::{
    Router,
    extract::{Path, State},
    response::Html,
    routing::{get, post},
};
use tracing::info;

use crate::error::{AppError, AppResult};
use crate::reservation::{get_reservations_db::get_reservation_item_by_edit_key, types::EditKey};
use crate::state::app_state::AppState;
use crate::util::time::format_time;

#[derive(Template)]
#[template(path = "cancel/cancel.html")]
struct CancelReservationTemplate {
    edit_key: String,
    start_time: String,
    end_time: String,
}

#[derive(Template)]
#[template(path = "cancel/cancelled.html")]
struct CancelledTemplate;

pub async fn cancel_reservation_page(
    State(state): State<AppState>,
    Path(raw_edit_key): Path<String>,
) -> AppResult<Html<String>> {
    let edit_key = EditKey::parse(&raw_edit_key).ok_or(AppError::NotFound)?;

    let item = get_reservation_item_by_edit_key(&state.db.pool, &edit_key.hash())
        .await?
        .ok_or(AppError::NotFound)?;

    let page = CancelReservationTemplate {
        edit_key: raw_edit_key,
        start_time: format_time(item.start_time),
        end_time: format_time(item.end_time),
    };

    Ok(Html(page.render()?))
}

pub async fn cancel_reservation(
    State(state): State<AppState>,
    Path(raw_edit_key): Path<String>,
) -> AppResult<Html<String>> {
    info!("Cancel reservation");

    let edit_key = EditKey::parse(&raw_edit_key).ok_or(AppError::NotFound)?;

    if !crate::reservation::edit_reservation_db::set_cancel_by_key(
        &state.db.pool,
        &edit_key.hash(),
        true,
    )
    .await?
    {
        return Err(AppError::NotFound);
    }

    Ok(Html(CancelledTemplate.render()?))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/reservations/cancel/{raw_edit_key}",
            get(cancel_reservation_page),
        )
        .route(
            "/reservations/cancel/{raw_edit_key}",
            post(cancel_reservation),
        )
}
