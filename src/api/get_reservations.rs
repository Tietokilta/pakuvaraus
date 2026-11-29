use crate::reservation::types::ReservationItem;
use crate::{error::AppResult, state::app_state::AppState};
use axum::extract::{Json, State};

/// List the time slots of all reservations.
#[utoipa::path(
    get,
    operation_id = "listReservations",
    path = "/reservations",
    tag = "reservations",
    responses(
        (status = OK, description = "Every reservation, including pending and cancelled ones", body = [ReservationItem]),
        (status = INTERNAL_SERVER_ERROR, description = "Internal server error", body = crate::error::ErrorResponse),
    )
)]
pub async fn get_reservations(
    State(state): State<AppState>,
) -> AppResult<Json<Vec<ReservationItem>>> {
    let reservations =
        crate::reservation::get_reservations_db::get_reservation_items(&state.db.pool).await?;

    Ok(Json(reservations.into_iter().collect()))
}
