//! The Mailpit harness: send through [`SmtpSender`](crate::email::SmtpSender) to a local
//! Mailpit and find the message through its API by the unique `Message-ID`, never as "the
//! latest message", so parallel test runs never read each other's mail.
//!
//! Mailpit listens on `127.0.0.1:$MAILPIT_SMTP_PORT` (SMTP) and `127.0.0.1:$MAILPIT_HTTP_PORT`
//! (API). The same variables are set locally and in CI. Only the loopback interface is used.

use std::collections::BTreeMap;
use std::time::Duration;

use serde::Deserialize;

use crate::email::{SmtpSettings, SmtpTls};

/// How often [`Mailpit::find_by_message_id`] re-queries the search API.
const POLL_INTERVAL: Duration = Duration::from_millis(25);

/// A Mailpit instance on the loopback interface.
#[derive(Debug, Clone)]
pub struct Mailpit {
    smtp_port: u16,
    api_base: String,
    client: reqwest::Client,
}

/// A name and an address as Mailpit reports them (an empty name when there is none).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct MailpitAddress {
    #[serde(rename = "Name")]
    pub name: String,
    #[serde(rename = "Address")]
    pub address: String,
}

impl MailpitAddress {
    pub fn new(name: &str, address: &str) -> Self {
        Self {
            name: name.to_owned(),
            address: address.to_owned(),
        }
    }
}

/// One stored message: the parsed fields and the raw headers.
#[derive(Debug, Clone)]
pub struct MailpitMessage {
    /// Mailpit's own ID.
    pub id: String,
    /// The `Message-ID` without angle brackets.
    pub message_id: String,
    pub from: MailpitAddress,
    pub to: Vec<MailpitAddress>,
    pub reply_to: Vec<MailpitAddress>,
    pub subject: String,
    /// The `text/plain` part.
    pub text: String,
    /// The `text/html` part; empty when there is none.
    pub html: String,
    /// Header name (as Mailpit spells it) to values.
    pub headers: BTreeMap<String, Vec<String>>,
}

impl MailpitMessage {
    /// The values of header `name`, matched without regard to case.
    pub fn header(&self, name: &str) -> Vec<&str> {
        self.headers
            .iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case(name))
            .flat_map(|(_, values)| values.iter().map(String::as_str))
            .collect()
    }
}

#[derive(Deserialize)]
struct SearchResult {
    messages: Vec<SearchEntry>,
}

#[derive(Deserialize)]
struct SearchEntry {
    #[serde(rename = "ID")]
    id: String,
    #[serde(rename = "MessageID")]
    message_id: String,
}

#[derive(Deserialize)]
struct MessageDetail {
    #[serde(rename = "ID")]
    id: String,
    #[serde(rename = "MessageID")]
    message_id: String,
    #[serde(rename = "From")]
    from: MailpitAddress,
    #[serde(rename = "To", default)]
    to: Option<Vec<MailpitAddress>>,
    #[serde(rename = "ReplyTo", default)]
    reply_to: Option<Vec<MailpitAddress>>,
    #[serde(rename = "Subject")]
    subject: String,
    #[serde(rename = "Text")]
    text: String,
    #[serde(rename = "HTML")]
    html: String,
}

fn port_from_env(name: &str) -> u16 {
    let raw = std::env::var(name).unwrap_or_else(|_| {
        panic!("{name} is not set: start Mailpit on 127.0.0.1 and export MAILPIT_SMTP_PORT and MAILPIT_HTTP_PORT")
    });
    raw.trim()
        .parse()
        .unwrap_or_else(|_| panic!("{name} is not a port number"))
}

impl Mailpit {
    /// Reads `MAILPIT_SMTP_PORT` and `MAILPIT_HTTP_PORT`. Panics when either is missing: the
    /// email integration tests need Mailpit and are never skipped.
    pub fn from_env() -> Self {
        let smtp_port = port_from_env("MAILPIT_SMTP_PORT");
        let http_port = port_from_env("MAILPIT_HTTP_PORT");
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("build the Mailpit API client");
        Self {
            smtp_port,
            api_base: format!("http://127.0.0.1:{http_port}/api/v1"),
            client,
        }
    }

    /// Plain-text SMTP to `127.0.0.1:$MAILPIT_SMTP_PORT`, without credentials.
    pub fn smtp_settings(&self) -> SmtpSettings {
        SmtpSettings {
            host: "127.0.0.1".to_owned(),
            port: self.smtp_port,
            tls: SmtpTls::None,
            credentials: None,
            timeout: Duration::from_secs(10),
        }
    }

    /// Finds the one message whose `Message-ID` is `message_id` (without angle brackets).
    ///
    /// Re-queries the search API on each tick of a short [`tokio::time::interval`] until the
    /// message is there, bounded by `wait` with [`tokio::time::timeout`]; nothing sleeps. Panics when the message does not arrive in
    /// time, or when more than one message has that ID.
    pub async fn find_by_message_id(&self, message_id: &str, wait: Duration) -> MailpitMessage {
        let id = tokio::time::timeout(wait, async {
            let mut poll = tokio::time::interval(POLL_INTERVAL);
            poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                poll.tick().await;
                if let Some(id) = self.search(message_id).await {
                    return id;
                }
            }
        })
        .await
        .unwrap_or_else(|_| {
            panic!("the message {message_id} did not arrive in Mailpit within {wait:?}")
        });
        self.message(&id).await
    }

    async fn get_json<T: serde::de::DeserializeOwned>(&self, url: reqwest::Url) -> T {
        let response = self
            .client
            .get(url.clone())
            .send()
            .await
            .unwrap_or_else(|err| panic!("the Mailpit API at {url} is unreachable: {err}"));
        assert!(
            response.status().is_success(),
            "the Mailpit API answered {} for {url}",
            response.status()
        );
        let bytes = response.bytes().await.expect("read the Mailpit answer");
        serde_json::from_slice(&bytes).expect("the Mailpit answer is the documented JSON")
    }

    fn url(&self, path: &str) -> reqwest::Url {
        reqwest::Url::parse(&format!("{}{path}", self.api_base)).expect("a Mailpit API URL")
    }

    /// Mailpit's ID of the message, once it is stored.
    async fn search(&self, message_id: &str) -> Option<String> {
        let mut url = self.url("/search");
        url.query_pairs_mut()
            .append_pair("query", &format!("message-id:\"{message_id}\""));
        let found: SearchResult = self.get_json(url).await;
        let matching: Vec<&SearchEntry> = found
            .messages
            .iter()
            .filter(|m| m.message_id == message_id)
            .collect();
        assert!(
            matching.len() <= 1,
            "{} messages have the Message-ID {message_id}",
            matching.len()
        );
        matching.first().map(|m| m.id.clone())
    }

    async fn message(&self, id: &str) -> MailpitMessage {
        let detail: MessageDetail = self.get_json(self.url(&format!("/message/{id}"))).await;
        let headers: BTreeMap<String, Vec<String>> = self
            .get_json(self.url(&format!("/message/{id}/headers")))
            .await;
        MailpitMessage {
            id: detail.id,
            message_id: detail.message_id,
            from: detail.from,
            to: detail.to.unwrap_or_default(),
            reply_to: detail.reply_to.unwrap_or_default(),
            subject: detail.subject,
            text: detail.text,
            html: detail.html,
            headers,
        }
    }
}
