//! `crates/agents/brain_gateway`'s ports, adapted to this service: agents are
//! checked by the same [`BrainAccess`] every `/brain/*` route shares (held
//! while a person drives the agent's computer), and screen notices come
//! from the computers' [`Screens`].

use std::sync::Arc;

use brain_gateway::domain::models::BrainCaller;
use brain_gateway::domain::ports::{BrainCallers, CallerRefusal, ClaimedNotice, ScreenNotices};
use computer_screen::domain::models::NoticeClaim;
use macro_user_id::user_id::MacroUserIdStr;

use crate::anthropic_gateway::brain::{BrainAccess, BrainRefusal};
use crate::computers::screen::Screens;

/// Agents checked by [`BrainAccess`].
pub(crate) struct AccessCallers(pub(crate) BrainAccess);

impl BrainCallers for AccessCallers {
    async fn authorize(&self, key: &str) -> Result<BrainCaller, CallerRefusal> {
        let brain = self
            .0
            .authorize_key(key)
            .await
            .map_err(|refusal| match refusal {
                BrainRefusal::Unauthenticated => CallerRefusal::Unauthenticated,
                BrainRefusal::Forbidden => CallerRefusal::Forbidden,
                BrainRefusal::OutOfAiCredits(reason) => CallerRefusal::OutOfAiCredits {
                    message: reason.message(),
                },
                BrainRefusal::Unavailable => CallerRefusal::Unavailable,
                BrainRefusal::Held { retry_after } => CallerRefusal::Held { retry_after },
            })?;
        Ok(BrainCaller {
            telemetry_id: agent_credentials::telemetry_id(brain.user_id.as_ref()),
            agent: brain.user_id,
            team_id: brain.team_id,
            payer: brain.payer,
        })
    }
}

/// Screen notices from the computers' screens, framed as the Anthropic
/// gateway frames them.
pub(crate) struct ScreenNoticeSource(pub(crate) Arc<Screens>);

impl ScreenNotices for ScreenNoticeSource {
    type Claim = NoticeClaim;

    async fn claim(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> Result<Vec<ClaimedNotice<NoticeClaim>>, rootcause::Report> {
        let pending = self
            .0
            .claim_notices(agent)
            .await
            .map_err(|error| rootcause::report!("{error:?}"))?;
        Ok(pending
            .iter()
            .map(|pending| ClaimedNotice {
                claim: pending.claim,
                frame: crate::anthropic_gateway::screen_notices::frame(pending),
            })
            .collect())
    }

    async fn delivered(&self, claims: Vec<NoticeClaim>) {
        if let Err(error) = self.0.notices_delivered(&claims).await {
            tracing::warn!(error = ?error, "could not delete delivered screen notices");
        }
    }

    async fn returned(&self, claims: Vec<NoticeClaim>) {
        if let Err(error) = self.0.notices_returned(&claims).await {
            tracing::warn!(error = ?error, "could not give screen notices back");
        }
    }
}
