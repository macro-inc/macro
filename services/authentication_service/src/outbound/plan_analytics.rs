//! Effective seat observations for analytics. Billing owns the tier decision.
use std::{sync::Arc, time::Duration};

use ai_billing_core::EntitlementSource;
use ai_billing_outbound::RolesTeamsEntitlementSource;
use analytics_client::AnalyticsClient;
use chrono::{SecondsFormat, Utc};
use hmac::{Hmac, Mac};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use roles_and_permissions_core::service::UserRolesAndPermissionsServiceImpl;
use roles_and_permissions_outbound::pgpool::MacroDB;
use sha2::Sha256;
use teams_core::{
    team_analytics::{TeamAnalytics, TeamAnalyticsEvent},
    team_repo::TeamRepository,
};
use teams_outbound::{team_analytics::AnalyticsClientTeamAnalytics, team_repo::TeamRepositoryImpl};
use tokio::sync::Semaphore;
use tokio_util::task::TaskTracker;

type Resolver =
    RolesTeamsEntitlementSource<UserRolesAndPermissionsServiceImpl<MacroDB>, TeamRepositoryImpl>;

/// Analytics runs outside billing transactions. Each observation resolves one member's
/// own effective seat, including personal fallback after a team stops paying.
#[derive(Clone)]
pub(crate) struct PlanAnalytics {
    client: Arc<AnalyticsClient>,
    resolver: Resolver,
    teams: TeamRepositoryImpl,
    tasks: TaskTracker,
    slots: Arc<Semaphore>,
    signing_key: Option<Arc<str>>,
}

impl PlanAnalytics {
    pub(crate) fn new(
        client: Arc<AnalyticsClient>,
        resolver: Resolver,
        teams: TeamRepositoryImpl,
        tasks: TaskTracker,
        signing_key: Option<String>,
    ) -> Self {
        Self {
            client,
            resolver,
            teams,
            tasks,
            slots: Arc::new(Semaphore::new(4)),
            signing_key: signing_key.map(Into::into),
        }
    }

    pub(crate) fn enabled(&self) -> bool {
        self.signing_key.is_some()
    }

    pub(crate) async fn team_was_paying(&self, team: uuid::Uuid) -> Option<bool> {
        self.teams
            .get_team_payment_status(&team)
            .await
            .inspect_err(|error| tracing::warn!(?error, "unable to compare prior billing state"))
            .ok()
    }

    pub(crate) fn observe(&self, user: &MacroUserIdStr<'_>) {
        if self.enabled() {
            let this = self.clone();
            let user = user.clone().into_owned();
            self.tasks.spawn(async move { this.capture(&user).await });
        }
    }

    pub(crate) fn observe_team(&self, team: uuid::Uuid) {
        if self.enabled() {
            let this = self.clone();
            self.tasks.spawn(async move {
                for delay in [0, 1, 4] {
                    if delay > 0 {
                        tokio::time::sleep(Duration::from_secs(delay)).await;
                    }
                    let members = {
                        let Ok(_slot) = this.slots.acquire().await else {
                            return;
                        };
                        this.teams.get_billable_team_members(&team).await
                    };
                    match members {
                        Ok(members) => {
                            for member in members {
                                this.capture(&member.user_id).await;
                            }
                            return;
                        }
                        Err(error) => {
                            tracing::warn!(?error, "could not observe team billing plans")
                        }
                    }
                }
            });
        }
    }

    async fn capture(&self, user: &MacroUserIdStr<'_>) {
        let Some(key) = self.signing_key.as_deref() else {
            return;
        };
        for delay in [0, 1, 4] {
            if delay > 0 {
                tokio::time::sleep(Duration::from_secs(delay)).await;
            }
            let Ok(_slot) = self.slots.acquire().await else {
                return;
            };
            let observed_at = Utc::now().to_rfc3339_opts(SecondsFormat::Micros, true);
            let plan = match self.resolver.user_plan(user).await {
                Ok(plan) => plan,
                Err(error) => {
                    tracing::warn!(?error, "could not read effective plan for analytics");
                    continue;
                }
            };
            let id = user.as_ref().to_ascii_lowercase();
            let tier = plan.tier.to_string();
            let signature = sign_observation(key, &id, &tier, &observed_at);
            match self.client.track_posthog(&id, "account_plan_observed", serde_json::json!({
                "macro_environment": "prod", "plan_source": "macro_billing",
                "effective_plan": tier, "plan_observed_at": observed_at, "plan_signature": signature,
            })).await {
                Ok(_) => return,
                Err(error) => tracing::warn!(?error, "could not publish effective plan observation"),
            }
        }
    }
}

fn sign_observation(key: &str, id: &str, tier: &str, observed_at: &str) -> String {
    let mut mac =
        Hmac::<Sha256>::new_from_slice(key.as_bytes()).expect("HMAC accepts all key lengths");
    mac.update(format!("macro-billing-v1\n{id}\n{tier}\n{observed_at}").as_bytes());
    format!("{:x}", mac.finalize().into_bytes())
}

/// Preserve ordinary team analytics and observe the account affected by a committed change.
#[derive(Clone)]
pub(crate) struct TeamPlanAnalytics {
    pub(crate) events: AnalyticsClientTeamAnalytics,
    pub(crate) plans: PlanAnalytics,
}

impl TeamAnalytics for TeamPlanAnalytics {
    type Err = String;

    async fn track_team_event(&self, event: TeamAnalyticsEvent) -> Result<(), Self::Err> {
        match &event {
            TeamAnalyticsEvent::TeamCreated { owner_id, .. } => self.plans.observe(owner_id),
            TeamAnalyticsEvent::TeamJoined { member_id, .. }
            | TeamAnalyticsEvent::TeamLeft { member_id, .. } => self.plans.observe(member_id),
            TeamAnalyticsEvent::TeamInvited { .. } => {}
        }
        self.events.track_team_event(event).await
    }

    fn member_plan_changed(&self, member: &MacroUserIdStr<'_>) {
        self.plans.observe(member);
    }
}

#[cfg(test)]
mod test {
    use super::sign_observation;
    #[test]
    fn signs_the_same_bytes_as_the_destination() {
        assert_eq!(
            sign_observation(
                "fixture-only-key-for-plan-contract-unit-tests",
                "macro|member@example.com",
                "business",
                "2026-12-07T12:00:00.123456Z"
            ),
            "c5685383c6dac2a2ca1a7f2b9d11f99f400f26ffc9e3e0e3b6d38082c9b6b30d"
        );
    }
}
