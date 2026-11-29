use axum::{
    extract::{Json, Path, State, rejection::PathRejection},
    http::header,
    response::IntoResponse,
};
use tracing::info;

use crate::{
    error::{AppError, AppResult, ErrorResponse},
    reservation::{
        edit_reservation_db::set_cancel_by_key,
        get_reservations_db::get_reservation_by_key,
        types::{EditKey, OwnReservation},
    },
    state::app_state::AppState,
};

/// The key in the path. One that cannot be a key, even one that is not text
/// at all, gets the same answer as a key no reservation has.
fn edit_key(path: Result<Path<String>, PathRejection>) -> Result<EditKey, AppError> {
    let Path(raw) = path.map_err(|_| AppError::NotFound)?;
    EditKey::parse(&raw).ok_or(AppError::NotFound)
}

/// Show a reservation by the key from its confirmation email.
#[utoipa::path(
    get,
    operation_id = "getReservation",
    path = "/reservations/{edit_key}",
    tag = "reservations",
    params(("edit_key" = String, Path, description = "Key from the confirmation email")),
    responses(
        (status = OK, description = "The reservation, without personal data", body = OwnReservation),
        (status = NOT_FOUND, description = "No reservation has this key", body = ErrorResponse),
        (status = INTERNAL_SERVER_ERROR, description = "Internal server error", body = ErrorResponse),
    )
)]
pub async fn get_reservation(
    State(state): State<AppState>,
    path: Result<Path<String>, PathRejection>,
) -> AppResult<impl IntoResponse> {
    let edit_key = edit_key(path)?;
    let reservation = get_reservation_by_key(&state.db.pool, &edit_key.hash())
        .await?
        .ok_or(AppError::NotFound)?;

    // The address holds the key, and the status changes when it is cancelled
    Ok((
        [(header::CACHE_CONTROL, "private, no-store")],
        Json(reservation),
    ))
}

/// Cancel a reservation with the key from its confirmation email.
#[utoipa::path(
    post,
    operation_id = "cancelReservation",
    path = "/reservations/{edit_key}/cancel",
    tag = "reservations",
    params(("edit_key" = String, Path, description = "Key from the confirmation email")),
    responses(
        (status = OK, description = "The reservation is cancelled, or already was", body = OwnReservation),
        (status = NOT_FOUND, description = "No reservation has this key", body = ErrorResponse),
        (status = INTERNAL_SERVER_ERROR, description = "Internal server error", body = ErrorResponse),
    )
)]
pub async fn cancel_reservation(
    State(state): State<AppState>,
    path: Result<Path<String>, PathRejection>,
) -> AppResult<Json<OwnReservation>> {
    info!("Cancel reservation");

    let edit_key = edit_key(path)?;
    let reservation = set_cancel_by_key(&state.db.pool, &edit_key.hash(), true)
        .await?
        .ok_or(AppError::NotFound)?;

    Ok(Json(reservation))
}
