use chrono::DateTime;
use chrono::Utc;

pub fn format_time(dt: DateTime<Utc>) -> String {
    dt.format("%Y-%m-%d %H:%M").to_string()
}

pub fn format_duration(dur: chrono::Duration) -> String {
    let total_minutes = dur.num_minutes();
    let hours = total_minutes / 60;
    let minutes = total_minutes % 60;

    format!("{hours}h {minutes}m")
}
