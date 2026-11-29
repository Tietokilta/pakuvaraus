//! iCalendar feeds for calendar apps to subscribe to.
//!
//! `/calendar.ics` is public and has only when the van is taken. The admin feed
//! adds who reserved it. Calendar apps can't log in, so its URL carries a
//! secret token that an admin generates on `/admin`.
//!
//! Both are in English unless `?lang=fi` asks for Finnish; the texts are in
//! `texts`.

use axum::{
    Router,
    extract::{Path, Query, State},
    http::header,
    response::{IntoResponse, Response},
    routing::get,
};
use icalendar::{Calendar, Component, Event, EventLike, EventStatus};
use std::collections::HashMap;

use crate::{
    auth::calendar_token::reservations_for_calendar_token,
    error::{AppError, AppResult},
    reservation::{get_reservations_db::get_busy_slots, types::EditKey},
    state::app_state::AppState,
};

mod texts;
use texts::Lang;

/// A map, so no query string can make a feed fail: before languages, feeds
/// ignored the query entirely.
type FeedQuery = Query<HashMap<String, String>>;

fn lang(query: &HashMap<String, String>) -> Lang {
    Lang::from_param(query.get("lang").map(String::as_str))
}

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

async fn public_feed(
    State(state): State<AppState>,
    Query(query): FeedQuery,
) -> AppResult<Response> {
    let t = lang(&query).texts();
    let mut calendar = Calendar::new();
    calendar
        .name(t.public_name)
        .ttl(&chrono::Duration::hours(1));
    for slot in get_busy_slots(&state.db.pool, None, None).await? {
        let summary = if slot.approved {
            t.reserved
        } else {
            t.reserved_pending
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
    Query(query): FeedQuery,
) -> AppResult<Response> {
    let t = lang(&query).texts();
    let raw = file.strip_suffix(".ics").unwrap_or(&file);
    let token = EditKey::parse(raw).ok_or(AppError::NotFound)?;
    let reservations = reservations_for_calendar_token(&state.db.pool, &token)
        .await?
        .ok_or(AppError::NotFound)?;

    let admin_url = format!("{}/admin", state.config.base_url.trim_end_matches('/'));
    let mut calendar = Calendar::new();
    calendar.name(t.admin_name).ttl(&chrono::Duration::hours(1));
    for r in reservations {
        if r.cancelled {
            continue;
        }
        let pending = if r.approved { "" } else { t.pending_suffix };
        let guild = if r.internal { t.guild_suffix } else { "" };
        let description = format!(
            "{}: {}\n{}: {}\n{}: {}\n{}",
            t.email,
            r.email.as_str(),
            t.guild_use,
            if r.internal { t.yes } else { t.no },
            t.status,
            if r.approved { t.approved } else { t.pending },
            (t.reservation_on)(r.id, &admin_url),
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
