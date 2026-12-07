use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use utoipa::ToSchema;

use crate::{
    domain::{Address, Email, FullName, Phone, RawTimeRange, TimeRange},
    email::email_templates::ReservationEmail,
    util::time::format_time,
};
use std::ops::Deref;

//Validated

#[derive(sqlx::FromRow)]
#[allow(clippy::struct_field_names, unused)]
pub struct Reservation {
    pub id: i32,
    pub full_name: FullName,
    pub email: Email,
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
    pub internal: bool,
    pub approved: bool,
    pub cancelled: bool,
}

//Sorted validated reservations

pub struct SortedReservations(Box<[Reservation]>);

impl SortedReservations {
    pub fn new(mut v: Vec<Reservation>) -> Self {
        v.sort_by_key(|r| r.start_time);
        Self(v.into_boxed_slice())
    }
}

impl Deref for SortedReservations {
    type Target = [Reservation];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

//Request

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateReservation {
    pub full_name: FullName,
    pub address: Address,
    pub email: Email,
    pub phone_number: Phone,
    // `start_time` and `end_time` in the JSON
    #[serde(flatten)]
    #[schema(value_type = RawTimeRange, inline)]
    pub time: TimeRange,
    /// Reserved for guild use rather than a member's personal use
    pub internal: bool,
    pub used_outside_finland: bool,
}

impl<'a> From<&'a CreateReservation> for ReservationEmail<'a> {
    fn from(value: &'a CreateReservation) -> Self {
        Self {
            email: &value.email,
            name: &value.full_name,
            phone_number: &value.phone_number,
            start_time: format_time(value.time.start()),
            end_time: format_time(value.time.end()),
            used_outside_finland: value.used_outside_finland,
        }
    }
}

/// When the van is taken, without personal data.
#[derive(Serialize, ToSchema)]
pub struct ReservationItem {
    /// Only for the public calendar feed's stable event UIDs
    #[serde(skip)]
    pub id: i32,
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
    /// Reserved for guild use. A member's reservation can't overlap a guild
    /// one, but a guild reservation may overlap a member's.
    pub internal: bool,
    /// Approved by an admin; otherwise the request is still pending
    pub approved: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ReservationStatus {
    /// Waiting for an admin to approve it
    Pending,
    Approved,
    Cancelled,
}

/// A reservation as its requester sees it. It holds no personal data, so it is
/// safe to show to anyone who has the edit key.
#[derive(Serialize, ToSchema)]
pub struct OwnReservation {
    /// Reservation number, for referring to it when contacting the van manager
    pub id: i32,
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
    /// Reserved for guild use rather than a member's personal use
    pub internal: bool,
    pub status: ReservationStatus,
}

impl ReservationStatus {
    const fn of(approved: bool, cancelled: bool) -> Self {
        if cancelled {
            Self::Cancelled
        } else if approved {
            Self::Approved
        } else {
            Self::Pending
        }
    }
}

impl From<Reservation> for OwnReservation {
    fn from(r: Reservation) -> Self {
        Self {
            id: r.id,
            start_time: r.start_time,
            end_time: r.end_time,
            internal: r.internal,
            status: ReservationStatus::of(r.approved, r.cancelled),
        }
    }
}

/// The columns the queries by edit key read. They leave out the name and the
/// email, which only admins may read, so a key never gives access to them.
pub struct OwnReservationRow {
    pub id: i32,
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
    pub internal: bool,
    pub approved: bool,
    pub cancelled: bool,
}

impl From<OwnReservationRow> for OwnReservation {
    fn from(r: OwnReservationRow) -> Self {
        Self {
            id: r.id,
            start_time: r.start_time,
            end_time: r.end_time,
            internal: r.internal,
            status: ReservationStatus::of(r.approved, r.cancelled),
        }
    }
}

//Overlaps

#[derive(Copy, Clone)]
pub struct Overlap {
    pub other_id: i32,
    pub duration: chrono::Duration,
}

//Edit key

pub struct EditKey(String);

#[derive(Clone, PartialEq, Eq)]
pub struct EditKeyHash([u8; 32]);

impl EditKey {
    pub fn new() -> Self {
        let mut bytes = [0u8; 32];
        rand::fill(&mut bytes);
        Self(URL_SAFE_NO_PAD.encode(bytes))
    }

    pub fn parse(s: &str) -> Option<Self> {
        let bytes = URL_SAFE_NO_PAD.decode(s).ok()?;
        (bytes.len() == 32).then(|| Self(s.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn hash(&self) -> EditKeyHash {
        EditKeyHash(Sha256::digest(self.0.as_bytes()).into())
    }
}

impl EditKeyHash {
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }
}
