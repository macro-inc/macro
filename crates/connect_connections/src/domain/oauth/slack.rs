//! The Slack bot a user's `slack` connection installs for their App Home.

use uuid::Uuid;
use zeroize::Zeroizing;

use connect_core::domain::{Error, ports::SlackBot};

use super::{OAuthService, contexts::slack_bot_context};

/// The connection row whose bot publishes a user's App Home in Slack.
pub(super) const SLACK_APP_ID: &str = "slack";

impl OAuthService {
    /// The Slack bot stored with this user's `slack` connection, if its
    /// consent installed one. Connections from before the bot, or through a
    /// customer's own Slack app without one, have none.
    pub async fn slack_bot(
        &self,
        customer_id: Uuid,
        user_id: &str,
    ) -> Result<Option<SlackBot>, Error> {
        let Some(sealed) = self
            .repository
            .slack_bot(customer_id, user_id, SLACK_APP_ID)
            .await?
        else {
            return Ok(None);
        };
        let mut opened = self
            .cipher
            .open(
                customer_id,
                slack_bot_context(sealed.connection_id),
                &sealed.envelope,
            )
            .await?;
        Ok(Some(SlackBot {
            connection_id: sealed.connection_id,
            team_id: sealed.team_id,
            slack_user_id: sealed.slack_user_id,
            token: Zeroizing::new(std::mem::take(&mut opened.access_token)),
        }))
    }

    /// Drops a connection's stored bot: Slack said its token is dead (the app
    /// was uninstalled from the workspace).
    pub async fn forget_slack_bot(&self, connection_id: Uuid) -> Result<(), Error> {
        self.repository.delete_slack_bot(connection_id).await
    }
}
