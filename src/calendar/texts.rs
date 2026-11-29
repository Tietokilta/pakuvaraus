//! Every text in the calendar feeds, in each language.
//!
//! To add a text, add a field to `Texts`; the compiler then asks for it in
//! every language. To add a language, add a `Lang` variant and its `Texts`.

/// The feed language, from `?lang=`.
#[derive(Clone, Copy)]
pub enum Lang {
    En,
    Fi,
}

impl Lang {
    /// English for anything but a known language, so a subscription URL with
    /// a missing, empty or unknown `lang` keeps working as it did before.
    pub const fn from_param(lang: Option<&str>) -> Self {
        match lang {
            Some(l) if l.eq_ignore_ascii_case("fi") => Self::Fi,
            _ => Self::En,
        }
    }

    pub const fn texts(self) -> &'static Texts {
        match self {
            Self::En => &EN,
            Self::Fi => &FI,
        }
    }
}

pub struct Texts {
    pub public_name: &'static str,
    pub reserved: &'static str,
    pub reserved_pending: &'static str,
    pub admin_name: &'static str,
    /// Appended to the reserver's name
    pub guild_suffix: &'static str,
    /// Appended to the reserver's name, after `guild_suffix`
    pub pending_suffix: &'static str,
    pub email: &'static str,
    pub guild_use: &'static str,
    pub yes: &'static str,
    pub no: &'static str,
    pub status: &'static str,
    pub approved: &'static str,
    pub pending: &'static str,
    /// The last description line, from the reservation id and the admin page URL
    pub reservation_on: fn(i32, &str) -> String,
}

static EN: Texts = Texts {
    public_name: "Pakuvaraus",
    reserved: "Van reserved",
    reserved_pending: "Van reserved (pending)",
    admin_name: "Pakuvaraus (admin)",
    guild_suffix: " [guild]",
    pending_suffix: " (pending)",
    email: "Email",
    guild_use: "Guild use",
    yes: "yes",
    no: "no",
    status: "Status",
    approved: "approved",
    pending: "pending",
    reservation_on: |id, url| format!("Reservation {id} on {url}"),
};

static FI: Texts = Texts {
    public_name: "Pakuvaraus",
    reserved: "Paku varattu",
    reserved_pending: "Paku varattu (odottaa hyväksyntää)",
    admin_name: "Pakuvaraus (ylläpito)",
    guild_suffix: " [killan käyttöön]",
    pending_suffix: " (odottaa hyväksyntää)",
    email: "Sähköposti",
    guild_use: "Killan käyttöön",
    yes: "kyllä",
    no: "ei",
    status: "Tila",
    approved: "hyväksytty",
    pending: "odottaa hyväksyntää",
    reservation_on: |id, url| format!("Varaus {id} sivulla {url}"),
};
