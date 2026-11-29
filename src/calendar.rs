//! iCalendar feeds for calendar apps to subscribe to.
//!
//! `/calendar.ics` is public and has only when the van is taken. The admin feed
//! adds who reserved it. Calendar apps can't log in, so its URL carries a
//! secret token that an admin generates on `/admin`.

use axum::{
    Router,
    extract::{Path, State},
    http::header,
    response::{IntoResponse, Response},
    routing::get,
};
use icalendar::{Calendar, Component, Event, EventLike, EventStatus};

use crate::{
    auth::calendar_token::reservations_for_calendar_token,
    error::{AppError, AppResult},
    reservation::{get_reservations_db::get_busy_slots, types::EditKey},
    state::app_state::AppState,
};

/// Path of the admin feed for a token.
pub fn admin_feed_path(token: &EditKey) -> String {
    format!("/calendar/admin/{}.ics", token.as_str())
}

/// The name as one line. icalendar escapes LF but nothing else, and RFC 5545
/// forbids control characters in text; some apps also read CR and the Unicode
/// line separators as line breaks.
fn one_line(s: &str) -> String {
    s.split(|c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

const fn status(approved: bool) -> EventStatus {
    if approved {
        EventStatus::Confirmed
    } else {
        EventStatus::Tentative
    }
}

fn ics_response(calendar: &Calendar, cache: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/calendar; charset=utf-8"),
            (header::CACHE_CONTROL, cache),
        ],
        calendar.to_string(),
    )
        .into_response()
}

async fn public_feed(State(state): State<AppState>) -> AppResult<Response> {
    let mut calendar = Calendar::new();
    calendar.name("Pakuvaraus").ttl(&chrono::Duration::hours(1));
    for slot in get_busy_slots(&state.db.pool, None, None).await? {
        let summary = if slot.approved {
            "Van reserved"
        } else {
            "Van reserved (pending)"
        };
        calendar.push(
            Event::with_uid(&format!("reservation-{}@pakuvaraus", slot.id))
                .starts(slot.start_time)
                .ends(slot.end_time)
                .summary(summary)
                .status(status(slot.approved))
                .done(),
        );
    }
    Ok(ics_response(&calendar.done(), "public, max-age=300"))
}

async fn admin_feed(
    State(state): State<AppState>,
    Path(file): Path<String>,
) -> AppResult<Response> {
    let raw = file.strip_suffix(".ics").unwrap_or(&file);
    let token = EditKey::parse(raw).ok_or(AppError::NotFound)?;
    let reservations = reservations_for_calendar_token(&state.db.pool, &token)
        .await?
        .ok_or(AppError::NotFound)?;

    let admin_url = format!("{}/admin", state.config.base_url.trim_end_matches('/'));
    let mut calendar = Calendar::new();
    calendar
        .name("Pakuvaraus (admin)")
        .ttl(&chrono::Duration::hours(1));
    for r in reservations {
        if r.cancelled {
            continue;
        }
        let pending = if r.approved { "" } else { " (pending)" };
        let guild = if r.internal { " [guild]" } else { "" };
        let description = format!(
            "Email: {}\nGuild use: {}\nStatus: {}\nReservation {} on {admin_url}",
            r.email.as_str(),
            if r.internal { "yes" } else { "no" },
            if r.approved { "approved" } else { "pending" },
            r.id,
        );
        calendar.push(
            Event::with_uid(&format!("reservation-{}@pakuvaraus", r.id))
                .starts(r.start_time)
                .ends(r.end_time)
                .summary(&format!(
                    "{}{guild}{pending}",
                    one_line(r.full_name.as_str())
                ))
                .description(&description)
                .status(status(r.approved))
                .done(),
        );
    }
    Ok(ics_response(&calendar.done(), "private, no-store"))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/calendar.ics", get(public_feed))
        .route("/calendar/admin/{file}", get(admin_feed))
}
