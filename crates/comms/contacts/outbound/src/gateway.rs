#[cfg(test)]
mod test;

use connection_gateway_client::ConnectionGatewayClient;
use contacts_core::models::invalidation::ContactsInvalidation;
use contacts_core::ports::ContactsNotifier;
use entity_kind::EntityType;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use serde::Serialize;

/// The `contacts_invalidation` body. `changed` is omitted when the change is
/// unknown, which is also the whole body older clients ignore.
#[derive(Serialize)]
struct InvalidationBody<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    changed: Option<&'a [MacroUserIdStr<'static>]>,
}

/// Notifier that sends invalidation messages through the connection gateway.
pub struct ConnectionGatewayNotifier {
    client: ConnectionGatewayClient,
}

impl ConnectionGatewayNotifier {
    /// Creates a new notifier with the given gateway URL and internal auth key.
    pub fn new(internal_auth_key: String, url: String) -> Result<Self, Report> {
        let client = ConnectionGatewayClient::try_new(internal_auth_key, url)
            .map_err(|error| rootcause::report!(error.into_boxed_dyn_error()))?;
        Ok(Self { client })
    }

    /// Errors drop their URL, which names the user.
    #[tracing::instrument(
        name = "contacts.invalidate",
        skip_all,
        fields(changed = invalidation.changed().map(|changed| changed.len() as i64)),
        err
    )]
    async fn invalidate_contacts(&self, invalidation: &ContactsInvalidation) -> Result<(), Report> {
        let body = InvalidationBody {
            changed: invalidation.changed(),
        };
        self.client
            .send_message(
                EntityType::User.with_entity_str(invalidation.user().as_ref()),
                "contacts_invalidation".to_owned(),
                serde_json::to_value(&body)?,
            )
            .await
            .map_err(|error| rootcause::report!(error.into_boxed_dyn_error()))?;
        Ok(())
    }
}

impl ContactsNotifier for ConnectionGatewayNotifier {
    async fn invalidate_contacts_for_users(
        &self,
        invalidations: Vec<ContactsInvalidation>,
    ) -> Result<(), Report> {
        for invalidation in invalidations {
            self.invalidate_contacts(&invalidation)
                .await
                .inspect_err(|e| tracing::error!(error = ?e, "Failed to invalidate contacts"))
                .ok();
        }
        Ok(())
    }
}
