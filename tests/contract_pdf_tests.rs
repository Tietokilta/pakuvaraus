//! Reads back the contract PDF sent to the approver and checks what it says, so that
//! typst updates that change layout, fonts or input handling show up as failures.

use axum_test::TestServer;
use pdf_extract::{Document, MediaBox, OutputDev, OutputError, Transform};
use serde_json::Value;
use sqlx::PgPool;

use crate::common::{
    APPROVER_EMAIL, TestSender, create_test_server,
    fixtures::{set, valid_create_reservation_json},
};

mod common;

const HETU: &str = "131052-308T";

fn reservation(used_outside_finland: bool) -> Value {
    let mut body = valid_create_reservation_json();
    set(&mut body, "hetu", HETU);
    set(&mut body, "used_outside_finland", used_outside_finland);
    body
}

async fn contract_pdf(server: &TestServer, sender: &TestSender, body: &Value) -> Vec<u8> {
    server
        .post("/reservations")
        .json(body)
        .await
        .assert_status_ok();
    let mail = sender
        .take()
        .into_iter()
        .find(|m| m.to == APPROVER_EMAIL)
        .expect("contract email to approver");
    let pdf = mail
        .attachments
        .into_vec()
        .pop()
        .expect("contract attachment");
    assert_eq!(pdf.content_type, "application/pdf");
    pdf.data
}

/// Text of each page, with line breaks collapsed to spaces.
fn pages(pdf: &[u8]) -> Vec<String> {
    pdf_extract::extract_text_from_mem_by_pages(pdf)
        .expect("PDF text to be extractable")
        .into_iter()
        .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

/// A character's page and position (PDF points, origin at the bottom left).
#[derive(Clone, Copy, Debug)]
struct Point {
    page: u32,
    x: f64,
    y: f64,
}

/// Characters in content-stream order with their position.
#[derive(Default)]
struct CharPositions {
    page: u32,
    chars: Vec<(Point, String)>,
}

impl OutputDev for CharPositions {
    fn begin_page(
        &mut self,
        page: u32,
        _: &MediaBox,
        _: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), OutputError> {
        self.page = page;
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn output_character(
        &mut self,
        trm: &Transform,
        _: f64,
        _: f64,
        _: f64,
        char: &str,
    ) -> Result<(), OutputError> {
        let point = Point {
            page: self.page,
            x: trm.m31,
            y: trm.m32,
        };
        self.chars.push((point, char.to_owned()));
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
}

impl CharPositions {
    fn of(pdf: &[u8]) -> Self {
        let doc = Document::load_mem(pdf).expect("PDF to parse");
        let mut out = Self::default();
        pdf_extract::output_doc(&doc, &mut out).expect("PDF text to be extractable");
        out
    }

    /// Centre of the first occurrence of `word` at or after character `from`.
    fn centre_of(&self, word: &str, from: usize) -> (usize, Point) {
        let chars: Vec<String> = word.chars().map(String::from).collect();
        let start = (from..self.chars.len())
            .find(|&i| {
                chars
                    .iter()
                    .enumerate()
                    .all(|(k, c)| self.chars.get(i + k).is_some_and(|(_, s)| s == c))
            })
            .expect("word in PDF");
        let first = self.chars.get(start).unwrap().0;
        let last = self.chars.get(start + chars.len() - 1).unwrap().0;
        let centre = Point {
            x: first.x.midpoint(last.x),
            ..first
        };
        (start, centre)
    }
}

#[sqlx::test]
async fn contract_contains_reserver_details(pool: PgPool) {
    let (server, sender) = create_test_server(pool);
    let pdf = contract_pdf(&server, &sender, &reservation(false)).await;
    let pages = pages(&pdf);

    assert_eq!(pages.len(), 2, "contract should be two pages");
    let terms = pages.first().unwrap();
    let details = pages.get(1).unwrap();

    assert!(terms.contains("Tietokilta ry:n pakettiauton luovutussopimus"));
    assert!(terms.contains("rekisteritunnus FOL-572"));
    assert!(terms.contains("15. Ajoneuvon vienti Suomen ulkopuolelle"));

    for expected in [
        "Lainaajan tiedot:",
        "Nimi: Temeu Teekkari",
        "Osoite: Konemiehentie 2",
        "Puhelinnumero: +358 9 31580001",
        "Sähköposti: teemu.teekkari@aalto.fi",
        &format!("Henkilötunnus: {HETU}"),
        "Alkuaika: 2026-10-12 15:00:00 UTC",
        "Loppuaika: 2026-10-12 18:00:00 UTC",
    ] {
        assert!(
            details.contains(expected),
            "missing {expected:?} in {details:?}"
        );
    }
}

#[sqlx::test]
async fn contract_renders_user_input_verbatim(pool: PgPool) {
    let (server, sender) = create_test_server(pool);
    let mut body = reservation(false);
    let name = "Åsa Öberg-Äijälä #panic(\"x\") *bold*";
    let address = "Otakaari 1 \"B\" <script> $x$ \\";
    set(&mut body, "full_name", name);
    set(&mut body, "address", address);

    let pdf = contract_pdf(&server, &sender, &body).await;
    let details = pages(&pdf).pop().unwrap();
    assert!(details.contains(&format!("Nimi: {name}")), "{details:?}");
    assert!(
        details.contains(&format!("Osoite: {address}")),
        "{details:?}"
    );
}

#[sqlx::test]
async fn contract_marks_use_outside_finland(pool: PgPool) {
    let (server, sender) = create_test_server(pool);

    for used_outside_finland in [true, false] {
        let mut body = reservation(used_outside_finland);
        // Different day each round so the reservations do not overlap
        let day = if used_outside_finland { "13" } else { "14" };
        set(&mut body, "start_time", format!("2026-10-{day}T10:00:00Z"));
        set(&mut body, "end_time", format!("2026-10-{day}T12:00:00Z"));

        let pdf = contract_pdf(&server, &sender, &body).await;
        let chars = CharPositions::of(&pdf);
        let marks: Vec<Point> = chars
            .chars
            .iter()
            .filter(|(_, c)| c == "✗")
            .map(|(p, _)| *p)
            .collect();
        assert_eq!(marks.len(), 1, "exactly one box should be ticked");
        let mark = *marks.first().unwrap();

        let (yes_at, yes) = chars.centre_of("KYLLÄ", 0);
        let (_, no) = chars.centre_of("EI", yes_at);
        let label = if used_outside_finland { yes } else { no };
        // The box sits just below its label; the labels are about 56 pt apart
        let in_box = mark.page == label.page
            && (mark.x - label.x).abs() < 20.0
            && (0.0..30.0).contains(&(label.y - mark.y));
        assert!(
            in_box,
            "used_outside_finland = {used_outside_finland}: mark at {mark:?}, KYLLÄ at {yes:?}, EI at {no:?}"
        );
    }
}
