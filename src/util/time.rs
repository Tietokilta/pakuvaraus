use chrono::{DateTime, Utc};
use chrono_tz::Europe::Helsinki;

pub fn format_time(dt: DateTime<Utc>) -> String {
    dt.with_timezone(&Helsinki)
        .format("%Y-%m-%d %H:%M %:z")
        .to_string()
}

pub fn format_duration(dur: chrono::Duration) -> String {
    let total_minutes = dur.num_minutes();
    let hours = total_minutes / 60;
    let minutes = total_minutes % 60;

    format!("{hours}h {minutes}m")
}
