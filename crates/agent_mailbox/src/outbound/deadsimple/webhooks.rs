//! Registering the account-wide `message.received` webhook: operator tooling
//! (`register_deadsimple_webhook`), not a mailbox port. The provider shows a
//! webhook's signing secret only in the answer that creates it.

use reqwest::Method;
use serde::{Deserialize, Serialize};

use super::{DeadSimple, Operation, data};
use crate::domain::ports::ProviderError;

/// The one event the webhook subscribes to.
pub const MESSAGE_RECEIVED: &str = "message.received";

/// A registered webhook, as the provider lists it.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Webhook {
    /// The provider's id.
    pub webhook_id: String,
    /// Where it delivers.
    pub url: String,
    /// What it delivers.
    #[serde(default)]
    pub events: Vec<String>,
    /// The inboxes it is limited to; empty is every inbox.
    #[serde(default)]
    pub inbox_ids: Vec<String>,
    /// Whether it delivers. An inactive webhook delivers nothing and the
    /// mail stays in its inbox.
    pub is_active: bool,
}

/// A webhook just created, with its signing secret.
pub struct CreatedWebhook {
    /// The provider's id.
    pub webhook_id: String,
    /// The signing secret, shown this once.
    pub secret: String,
}

impl std::fmt::Debug for CreatedWebhook {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CreatedWebhook")
            .field("webhook_id", &self.webhook_id)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct WebhookList {
    webhooks: Vec<Webhook>,
}

#[derive(Serialize)]
struct ActiveBody {
    is_active: bool,
}

#[derive(Serialize)]
struct CreateWebhookBody<'a> {
    url: &'a str,
    events: [&'static str; 1],
    description: &'static str,
}

impl DeadSimple {
    /// Every webhook on the account.
    pub async fn webhooks(&self) -> Result<Vec<Webhook>, ProviderError> {
        let list: WebhookList =
            data(self.request(Method::GET, "/v1/webhooks"), Operation::Other).await?;
        Ok(list.webhooks)
    }

    /// Turn a webhook's deliveries on or off. Turning it on also resets the
    /// provider's count of failures in a row, which disables it when full.
    pub async fn set_webhook_active(
        &self,
        webhook_id: &str,
        active: bool,
    ) -> Result<(), ProviderError> {
        let _: serde_json::Value = data(
            self.request(Method::PATCH, &format!("/v1/webhooks/{webhook_id}"))
                .json(&ActiveBody { is_active: active }),
            Operation::Other,
        )
        .await?;
        Ok(())
    }

    /// Register an account-wide `message.received` webhook to `url`: no
    /// inbox list, so it covers every agent mailbox, now and later.
    pub async fn create_mail_received_webhook(
        &self,
        url: &str,
    ) -> Result<CreatedWebhook, CreateWebhookError> {
        let created: serde_json::Value = data(
            self.request(Method::POST, "/v1/webhooks")
                .json(&CreateWebhookBody {
                    url,
                    events: [MESSAGE_RECEIVED],
                    description: "Macro agent mailboxes: wake the agent on new mail",
                }),
            Operation::Other,
        )
        .await
        .map_err(CreateWebhookError::Provider)?;
        created_webhook(&created)
    }
}

/// Why registering failed.
#[derive(Debug, thiserror::Error)]
pub enum CreateWebhookError {
    /// The provider refused or was unreachable; nothing was created.
    #[error(transparent)]
    Provider(ProviderError),
    /// The provider created a webhook but its answer had no id or secret:
    /// delete that webhook in the provider and register again.
    #[error(
        "the provider created a webhook but its answer had no {missing}; its fields were {fields:?}"
    )]
    Undecoded {
        /// What was missing.
        missing: &'static str,
        /// The answer's field names (never their values).
        fields: Vec<String>,
    },
}

/// The provider documents no shape for a created webhook beyond "the
/// signing secret, shown once", so the secret is the one string field whose
/// name says secret.
fn created_webhook(created: &serde_json::Value) -> Result<CreatedWebhook, CreateWebhookError> {
    let mut fields = created
        .as_object()
        .map(|object| object.keys().cloned().collect::<Vec<_>>())
        .unwrap_or_default();
    fields.sort();
    let undecoded = |missing| CreateWebhookError::Undecoded {
        missing,
        fields: fields.clone(),
    };
    let webhook_id = created
        .get("webhook_id")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| undecoded("webhook_id"))?;
    let secrets: Vec<&str> = created
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(name, _)| name.contains("secret") && !name.starts_with("endpoint_secret"))
        .filter_map(|(_, value)| value.as_str())
        .collect();
    let [secret] = secrets[..] else {
        return Err(undecoded("single signing secret"));
    };
    Ok(CreatedWebhook {
        webhook_id: webhook_id.to_owned(),
        secret: secret.to_owned(),
    })
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn a_created_webhook_reads_its_one_secret_and_never_reports_values() {
        let created = created_webhook(&serde_json::json!({
            "webhook_id": "wh-1",
            "url": "https://example.com/hook",
            "signing_secret": "s3cret",
            "endpoint_secret_set": false,
        }))
        .unwrap();
        let missing = created_webhook(&serde_json::json!({
            "webhook_id": "wh-1",
            "url": "https://example.com/hook",
        }));

        assert_eq!(
            (created.webhook_id.as_str(), created.secret.as_str()),
            ("wh-1", "s3cret")
        );
        let Err(CreateWebhookError::Undecoded { missing, fields }) = missing else {
            panic!("decoded without a secret");
        };
        assert_eq!(missing, "single signing secret");
        assert_eq!(fields, vec!["url".to_owned(), "webhook_id".to_owned()]);
    }
}
