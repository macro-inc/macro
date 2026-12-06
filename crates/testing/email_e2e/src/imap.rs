//! The real-server IMAP lab, and an independent IMAP client as the engine's
//! protocol oracle.

use crate::{Mail, Report};
use rootcause::prelude::*;
use serde_json::{Value, json};
use std::{path::PathBuf, process::Stdio};
use tokio::io::AsyncWriteExt;

/// Independent control of local Dovecot and Mailpit, outside Macro's engine.
#[derive(Clone, Debug)]
pub struct ImapLab {
    root: PathBuf,
    http: reqwest::Client,
}

impl ImapLab {
    fn local() -> Result<Self, Report> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../docker/imap-lab");
        if !root.join("generated/ca.pem").is_file() {
            bail!("prepare and start docker/imap-lab before an IMAP scenario");
        }
        Ok(Self {
            root,
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(10))
                .build()?,
        })
    }

    /// Synthetic account credentials; each address receives its own mail home.
    pub fn connect_request(&self, email: &str) -> Value {
        json!(
        {
            "requestId": uuid::Uuid::now_v7(),
            "emailAddress": email,
            "imap": {
                "endpoint": {
                    "host": "maillab.example.net",
                    "port": 993,
                    "tls": "implicit",
                    "username": email
                },
                "password": "pass"
            },
            "smtp": {
                "endpoint": {
                    "host": "maillab.example.net",
                    "port": 465,
                    "tls": "implicit",
                    "username": email
                },
                "password": "pass"
            },
            "confirmedHosts": [
                "maillab.example.net"
            ]
        }
        )
    }

    /// Inject MIME directly using an independent IMAP client.
    pub async fn deliver(&self, email: &str, mail: &Mail) -> Result<Value, Report> {
        use base64::Engine;
        let attachments: Vec<_> = mail
            .attachments
            .iter()
            .map(|part| {
                json!(
                {
                    "filename": part.filename,
                    "mimeType": part.mime_type,
                    "base64": base64::engine::general_purpose::STANDARD.encode(&part.bytes)
                }
                )
            })
            .collect();
        self.control(&json!(
        {
            "operation": "deliver",
            "email": email,
            "from": mail.from,
            "to": mail.to,
            "cc": mail.cc,
            "subject": mail.subject,
            "text": mail.text,
            "html": mail.html,
            "messageId": mail.message_id,
            "inReplyTo": mail.in_reply_to,
            "attachments": attachments
        }
        ))
        .await
    }

    /// Actual mail and flags at the server, independent from Macro's index.
    pub async fn messages(&self, email: &str) -> Result<Value, Report> {
        self.control(&json!({"operation":"messages","email":email}))
            .await
    }

    /// Change read state using another IMAP client.
    pub async fn set_read(&self, email: &str, message_id: &str, read: bool) -> Result<(), Report> {
        self.control(
            &json!({"operation":"setRead","email":email,"messageId":message_id,"read":read}),
        )
        .await?;
        Ok(())
    }

    /// The real receiving SMTP server's captured messages.
    pub async fn received(&self) -> Result<Value, Report> {
        Ok(self
            .http
            .get("http://127.0.0.1:19825/api/v1/messages")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?)
    }

    /// Original SMTP DATA from the real Dovecot relay, before Mailpit adds display headers.
    pub async fn submission_mime(&self, subject: &str) -> Result<Option<Value>, Report> {
        let value = self
            .control(&json!({"operation":"submissionMime","subject":subject}))
            .await?;
        Ok((!value.is_null()).then_some(value))
    }

    async fn control(&self, input: &Value) -> Result<Value, Report> {
        let mut process = tokio::process::Command::new("python3")
            .arg(self.root.join("control.py"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .context("could not start independent IMAP oracle")?;
        let mut input_pipe = process
            .stdin
            .take()
            .ok_or_else(|| report!("IMAP oracle has no input pipe"))?;
        input_pipe.write_all(&serde_json::to_vec(input)?).await?;
        input_pipe.shutdown().await?;
        drop(input_pipe);
        let output = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            process.wait_with_output(),
        )
        .await??;
        if !output.status.success() {
            bail!(
                "independent IMAP oracle failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        Ok(serde_json::from_slice(&output.stdout)?)
    }
}

/// The lab's LocalStack, which holds the local IMAP credential key.
pub(crate) const LAB_KMS_URL: &str = "http://127.0.0.1:19456";
/// The lab's submission listeners, as the engine reaches them.
const LAB_SUBMISSION: [(&str, &str); 2] = [
    ("maillab.example.net:465", "127.0.0.1:19465"),
    ("maillab.example.net:587", "127.0.0.1:19587"),
];

/// The settings that let `email_service` and `pubsub_workers`, which run the
/// IMAP engine in process, reach the lab.
pub(crate) struct ImapLaunch {
    lab: ImapLab,
}
impl ImapLaunch {
    pub(crate) fn prepare() -> Result<Self, Report> {
        Ok(Self {
            lab: ImapLab::local()?,
        })
    }

    /// The services' IMAP settings, with submission sent to `submission`
    /// instead of the lab when one is given.
    pub(crate) fn env(&self, submission: Option<&str>) -> Result<Vec<(String, String)>, Report> {
        Ok(vec![
            ("IMAP_TEST_ENDPOINT_MAP".into(), endpoint_map(submission)),
            (
                "IMAP_TEST_TRUST_ROOT_PEM".into(),
                std::fs::read_to_string(self.lab.root.join("generated/ca.pem"))?,
            ),
        ])
    }

    pub(crate) fn into_part(self) -> ImapPart {
        ImapPart { lab: self.lab }
    }
}

/// Where the engine reaches each lab host and port.
pub(crate) fn endpoint_map(submission: Option<&str>) -> String {
    let mut map = serde_json::Map::from_iter([
        (
            "maillab.example.net:993".to_owned(),
            json!("127.0.0.1:19993"),
        ),
        (
            "maillab.example.net:143".to_owned(),
            json!("127.0.0.1:19143"),
        ),
    ]);
    for (host, lab) in LAB_SUBMISSION {
        map.insert(host.to_owned(), json!(submission.unwrap_or(lab)));
    }
    Value::Object(map).to_string()
}

pub(crate) struct ImapPart {
    pub(crate) lab: ImapLab,
}
