//! The account-wide `message.received` webhook: email_service makes sure at
//! startup that its own delivers ([`DeadSimple::ensure_mail_received_webhook`]),
//! and the operator tool (`register_deadsimple_webhook`) creates it. Not a
//! mailbox port. The provider shows a webhook's signing secret only in the
//! answer that creates it, so only the tool creates one.

use reqwest::Method;
use serde::{Deserialize, Serialize};

use super::{DeadSimple, Operation, data};
use agent_mailbox_core::ports::ProviderError;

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
    /// Whether it delivers: the provider turns a webhook off after failures
    /// in a row.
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

    /// Turn a webhook's deliveries back on after the provider turned them
    /// off for failures in a row; also resets that count.
    pub async fn reactivate_webhook(&self, webhook_id: &str) -> Result<(), ProviderError> {
        let _: serde_json::Value = data(
            self.request(Method::PATCH, &format!("/v1/webhooks/{webhook_id}"))
                .json(&ActiveBody { is_active: true }),
            Operation::Other,
        )
        .await?;
        Ok(())
    }

    /// Make sure the account-wide `message.received` webhook to `url`
    /// delivers, turning it back on if the provider turned it off. Creating
    /// one is the operator tool's job, since only it can hand the secret on.
    pub async fn ensure_mail_received_webhook(
        &self,
        url: &str,
    ) -> Result<(Webhook, EnsuredWebhook), EnsureWebhookError> {
        let webhook = self
            .webhooks()
            .await
            .map_err(EnsureWebhookError::Provider)?
            .into_iter()
            .find(|webhook| webhook.url == url)
            .ok_or_else(|| EnsureWebhookError::Missing {
                url: url.to_owned(),
            })?;
        let account_wide = webhook.inbox_ids.is_empty()
            && webhook.events.iter().any(|event| event == MESSAGE_RECEIVED);
        if !account_wide {
            return Err(EnsureWebhookError::NotAccountWide {
                webhook_id: webhook.webhook_id,
                url: url.to_owned(),
            });
        }
        if webhook.is_active {
            return Ok((webhook, EnsuredWebhook::Delivering));
        }
        self.reactivate_webhook(&webhook.webhook_id)
            .await
            .map_err(EnsureWebhookError::Provider)?;
        Ok((webhook, EnsuredWebhook::TurnedBackOn))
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

/// How a webhook that delivers was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
pub enum EnsuredWebhook {
    /// It was delivering.
    Delivering,
    /// The provider had turned it off (failures in a row); it is back on.
    TurnedBackOn,
}

/// Why the webhook could not be made to deliver.
#[derive(Debug, thiserror::Error)]
pub enum EnsureWebhookError {
    /// The provider refused or was unreachable.
    #[error("could not read or change the provider's webhooks: {0}")]
    Provider(#[source] ProviderError),
    /// No webhook delivers to the URL: it was never registered, or deleted.
    #[error(
        "no deadsimple.email webhook delivers to {url}: register it with tooling/scripts/register-deadsimple-webhook.sh and put its secret in Doppler as DEADSIMPLE_WEBHOOK_SECRET"
    )]
    Missing {
        /// Where it should deliver.
        url: String,
    },
    /// The webhook to the URL is limited to some inboxes or other events.
    #[error(
        "webhook {webhook_id} to {url} is not an account-wide message.received webhook: delete it in the provider and register again"
    )]
    NotAccountWide {
        /// The provider's id.
        webhook_id: String,
        /// Where it delivers.
        url: String,
    },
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
