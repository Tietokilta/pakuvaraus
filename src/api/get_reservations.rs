use crate::reservation::types::ReservationItem;
use crate::{error::AppResult, state::app_state::AppState};
use axum::extract::{Json, Query, State};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use utoipa::IntoParams;

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RangeQuery {
    /// Only reservations that end after this time
    from: Option<DateTime<Utc>>,
    /// Only reservations that start before this time
    to: Option<DateTime<Utc>>,
}

/// List when the van is taken.
///
/// Returns pending and approved reservations that overlap `[from, to)`,
/// ordered by start time. Either bound may be left out. An empty or reversed
/// range returns an empty list. Cancelled reservations and personal data are
/// left out.
#[utoipa::path(
    get,
    operation_id = "listReservations",
    path = "/reservations",
    tag = "reservations",
    params(RangeQuery),
    responses(
        (status = OK, description = "Pending and approved reservations in the range", body = [ReservationItem]),
        (status = BAD_REQUEST, description = "`from` or `to` is not an RFC 3339 timestamp", body = String, content_type = "text/plain"),
        (status = INTERNAL_SERVER_ERROR, description = "Internal server error", body = crate::error::ErrorResponse),
    )
)]
pub async fn get_reservations(
    State(state): State<AppState>,
    Query(range): Query<RangeQuery>,
) -> AppResult<Json<Vec<ReservationItem>>> {
    let reservations = crate::reservation::get_reservations_db::get_busy_slots(
        &state.db.pool,
        range.from,
        range.to,
    )
    .await?;

    Ok(Json(reservations))
}
