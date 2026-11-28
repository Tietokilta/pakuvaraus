//! Input validation for reservation fields. These wrap third-party parsers (`hetu`,
//! `phonenumber`, `garde`), so they catch behaviour changes in those crates.

use chrono::{TimeZone, Utc};
use pakuvaraus::domain::{Address, Email, FullName, Hetu, Phone, TimeRange, Username};

#[test]
fn email_is_trimmed_and_lowercased() {
    let email: Email = " Teemu.Teekkari@Aalto.FI ".parse().unwrap();
    assert_eq!(email.as_str(), "teemu.teekkari@aalto.fi");
}

#[test]
fn email_accepts_common_forms() {
    for s in [
        "a@b.fi",
        "first.last+tag@sub.example.com",
        "teemu_teekkari@tietokilta.fi",
    ] {
        assert!(s.parse::<Email>().is_ok(), "{s}");
    }
}

#[test]
fn email_rejects_invalid() {
    for s in [
        "",
        "plain",
        "missing@",
        "@missing.fi",
        "two@@at.fi",
        "spa ce@x.fi",
    ] {
        assert!(s.parse::<Email>().is_err(), "{s:?}");
    }
}

#[test]
fn hetu_accepts_valid_and_normalizes_case() {
    for (input, stored) in [
        ("131052-308T", "131052-308T"),
        ("010594Y123W", "010594Y123W"),
        ("010101A123N", "010101A123N"),
        ("010101B123N", "010101B123N"),
        ("010101a123n", "010101A123N"),
    ] {
        let hetu = Hetu::parse(input);
        assert!(hetu.is_ok(), "{input} rejected");
        let hetu = hetu.unwrap();
        assert_eq!(hetu.as_str(), stored);
    }
}

#[test]
fn hetu_rejects_invalid() {
    for s in [
        "",
        "131052-308U",  // wrong checksum
        "311352-308T",  // invalid date
        "131052-000H",  // individual number out of range
        "010594Y9021",  // temporary identifier range (900-999)
        "131052Q308T",  // unknown century sign
        "131052-308",   // too short
        "131052-308TT", // too long
    ] {
        assert!(Hetu::parse(s).is_err(), "{s:?}");
    }
}

#[test]
fn hetu_debug_is_redacted() {
    let hetu = Hetu::parse("131052-308T").unwrap();
    assert!(!format!("{hetu:?}").contains("131052"));
}

#[test]
fn phone_defaults_to_finland_and_formats_internationally() {
    for (input, formatted) in [
        ("040 1234567", "+358 40 1234567"),
        ("0401234567", "+358 40 1234567"),
        ("+358401234567", "+358 40 1234567"),
        ("+358 50 123 4567", "+358 50 1234567"),
        ("09 31580001", "+358 9 31580001"),
        ("+46 70 123 45 67", "+46 70 123 45 67"),
    ] {
        let phone = Phone::parse(input);
        assert!(phone.is_ok(), "{input} rejected");
        let phone = phone.unwrap();
        assert_eq!(phone.to_string(), formatted, "{input}");
    }
}

#[test]
fn phone_rejects_invalid() {
    for s in ["", "123", "040", "phone", "+358 1", "+999 123456789"] {
        assert!(Phone::parse(s).is_err(), "{s:?}");
    }
}

#[test]
fn text_fields_trim_and_limit_length_in_characters() {
    let name = FullName::try_from("  Åsa Öberg  ".to_string()).unwrap();
    assert_eq!(name.as_str(), "Åsa Öberg");

    assert!(Address::try_from("ä".repeat(128)).is_ok());
    assert!(Address::try_from("ä".repeat(129)).is_err());
    assert!(Username::try_from("u".repeat(64)).is_ok());
    assert!(Username::try_from("u".repeat(65)).is_err());

    for empty in ["", "   ", "\t\n"] {
        assert!(FullName::try_from(empty.to_string()).is_err(), "{empty:?}");
    }
}

#[test]
fn time_range_requires_start_before_end() {
    let a = Utc.with_ymd_and_hms(2026, 10, 12, 10, 0, 0).unwrap();
    let b = Utc.with_ymd_and_hms(2026, 10, 12, 12, 0, 0).unwrap();
    let range = TimeRange::new(a, b).unwrap();
    assert_eq!((range.start(), range.end()), (a, b));
    assert!(TimeRange::new(b, a).is_err());
    assert!(TimeRange::new(a, a).is_err());
}
