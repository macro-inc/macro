//! `crates/ai/teammates/brain_gateway`'s ports, adapted to this service: agents are
//! checked by the same [`BrainAccess`] every `/brain/*` route shares (held
//! while a person drives the agent's computer), and screen notices come
//! from the computers' [`Screens`], and each call is stamped on its wake in
//! the same ledger the Anthropic gateway stamps ([`LedgerWakes`]).

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use agent_wake::WakeId;
use brain_gateway_core::models::BrainCaller;
use computer_screen_core::models::NoticeClaim;
use macro_user_id::user_id::MacroUserIdStr;
use teammate_billing_core::models::WakeStamp;
use {
    brain_gateway_core::ports::BrainCallers, brain_gateway_core::ports::CallerRefusal,
    brain_gateway_core::ports::ClaimedNotice, brain_gateway_core::ports::ScreenNotices,
    brain_gateway_core::ports::WakeStamps,
};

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

/// Teammates' wakes, stamped through the harness's [`crate::teammates::WakeStamper`].
pub(crate) struct LedgerWakes(pub(crate) Arc<dyn crate::teammates::WakeStamper>);

impl WakeStamps for LedgerWakes {
    fn stamp(
        &self,
        wake: WakeId,
        caller: BrainCaller,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        self.0.stamp(WakeStamp {
            wake,
            agent: caller.agent,
            team_id: caller.team_id,
        })
    }
}
