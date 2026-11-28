use std::sync::Mutex;

use async_trait::async_trait;
use pakuvaraus::email::{EmailError, attachment::Attachment, service::EmailSender};

pub const APPROVER_EMAIL: &str = "pakuvastaava@tietokilta.fi";

#[derive(PartialEq, Eq)]
pub struct SentMail {
    pub to: String,
    pub subject: String,
    pub html: String,
    pub attachments: Box<[Attachment]>,
}

pub struct TestSender {
    pub sent_mails: Mutex<Vec<SentMail>>,
}

impl TestSender {
    pub fn new() -> Self {
        Self {
            sent_mails: Mutex::default(),
        }
    }

    pub fn take(&self) -> Vec<SentMail> {
        std::mem::take(&mut *self.sent_mails.lock().unwrap())
    }
}

#[async_trait]
impl EmailSender for TestSender {
    async fn send(
        &self,
        to: String,
        subject: String,
        html: String,
        attachments: Box<[Attachment]>,
    ) -> Result<(), EmailError> {
        self.sent_mails.lock().unwrap().push(SentMail {
            to,
            subject,
            html,
            attachments,
        });
        Ok(())
    }
}

/// Fails every send, as an unreachable or rejecting mail provider would.
pub struct FailingSender;

#[async_trait]
impl EmailSender for FailingSender {
    async fn send(
        &self,
        _to: String,
        _subject: String,
        _html: String,
        _attachments: Box<[Attachment]>,
    ) -> Result<(), EmailError> {
        Err(EmailError::Rejected {
            status: reqwest::StatusCode::SERVICE_UNAVAILABLE,
            body: "mail provider down".to_string(),
        })
    }
}
