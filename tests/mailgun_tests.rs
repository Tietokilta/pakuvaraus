//! Runs the Mailgun client against a local HTTP server that records requests.
//! This checks the request the HTTP client builds; it does not reach Mailgun or test TLS.

use std::sync::{Arc, Mutex};

use axum::{
    Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::post,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use pakuvaraus::{
    email::{EmailError, attachment::Attachment, service::EmailSender},
    mailgun::{config::MailgunConfig, service::MailgunService},
};
use tokio::net::TcpListener;

#[derive(Default)]
struct Recorded {
    headers: Option<HeaderMap>,
    body: Vec<u8>,
}

#[derive(Clone)]
struct MockState {
    recorded: Arc<Mutex<Recorded>>,
    status: StatusCode,
}

async fn record(
    State(state): State<MockState>,
    headers: HeaderMap,
    body: Bytes,
) -> (StatusCode, &'static str) {
    *state.recorded.lock().unwrap() = Recorded {
        headers: Some(headers),
        body: body.to_vec(),
    };
    (state.status, "mock response body")
}

/// Starts a mock Mailgun endpoint answering with `status`. Returns its URL.
async fn mock_mailgun(status: StatusCode) -> (String, Arc<Mutex<Recorded>>) {
    let recorded = Arc::new(Mutex::default());
    let app = Router::new()
        .route("/v3/example.com/messages", post(record))
        .with_state(MockState {
            recorded: recorded.clone(),
            status,
        });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}/v3/example.com/messages"), recorded)
}

fn service(url: String) -> MailgunService {
    MailgunService::from_config(&MailgunConfig {
        url,
        api_user: "api".to_string(),
        api_key: "key-123".to_string(),
        from: "Pakuvaraus <noreply@example.com>".to_string(),
    })
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|w| w == needle.as_bytes())
}

#[tokio::test]
async fn sends_multipart_message_with_attachment() {
    let (url, recorded) = mock_mailgun(StatusCode::OK).await;
    let pdf = b"%PDF-1.7 fake contract".to_vec();

    service(url)
        .send(
            "teemu@example.com".to_string(),
            "Subject äö".to_string(),
            "<h1>Hello</h1>".to_string(),
            Box::new([Attachment {
                filename: "contract.pdf".to_string(),
                content_type: "application/pdf",
                data: pdf,
            }]),
        )
        .await
        .unwrap();

    let r = std::mem::take(&mut *recorded.lock().unwrap());
    let headers = r.headers.as_ref().expect("request to reach mock");
    let expected_auth = format!("Basic {}", STANDARD.encode("api:key-123"));
    assert_eq!(headers["authorization"].to_str().unwrap(), expected_auth);
    assert!(
        headers["content-type"]
            .to_str()
            .unwrap()
            .starts_with("multipart/form-data; boundary=")
    );

    let body = &r.body;
    for (name, value) in [
        ("from", "Pakuvaraus <noreply@example.com>"),
        ("to", "teemu@example.com"),
        ("subject", "Subject äö"),
        ("html", "<h1>Hello</h1>"),
    ] {
        let part = format!("name=\"{name}\"\r\n\r\n{value}\r\n");
        assert!(contains(body, &part), "missing form field {name}");
    }
    assert!(contains(
        body,
        "name=\"attachment\"; filename=\"contract.pdf\"\r\nContent-Type: application/pdf\r\n\r\n%PDF-1.7 fake contract\r\n"
    ));
}

#[tokio::test]
async fn rejected_request_returns_status_and_body() {
    let (url, _) = mock_mailgun(StatusCode::BAD_REQUEST).await;

    let err = service(url)
        .send(
            "teemu@example.com".to_string(),
            "s".to_string(),
            "h".to_string(),
            Box::new([]),
        )
        .await
        .unwrap_err();

    assert!(
        matches!(
            &err,
            EmailError::Rejected { status, body }
                if *status == StatusCode::BAD_REQUEST && body == "mock response body"
        ),
        "{err:?}"
    );
}

#[tokio::test]
async fn unreachable_server_returns_error() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);

    let err = service(format!("http://{addr}/v3/example.com/messages"))
        .send(
            "teemu@example.com".to_string(),
            "s".to_string(),
            "h".to_string(),
            Box::new([]),
        )
        .await
        .unwrap_err();

    assert!(matches!(err, EmailError::Reqwest(_)), "{err:?}");
}
