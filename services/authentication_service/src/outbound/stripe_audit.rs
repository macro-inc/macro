//! The daily Stripe audit's comparison with team and personal plan state.
//! Detects only; it never changes either side.

use std::sync::Arc;

use roles_and_permissions_core::model::RoleId;
use roles_and_permissions_core::port::UserRolesAndPermissionsService;
use stripe_sdk_types::StripeSdk;
use {stripe_inbox_core::audit::Mismatch, stripe_inbox_core::audit::MismatchKind};
use stripe_inbox_core::ports::DomainAudit;
use stripe_inbox_outbound::sdk::model::SubscriptionFacts;
use teams_core::team_repo::TeamRepository;

use crate::outbound::stripe_identity::PgStripeIdentity;

/// Compares a Stripe subscription with what teams and roles hold.
pub struct StripeDomainAudit<Teams, Roles> {
    pub teams: Teams,
    pub roles: Arc<Roles>,
    pub identity: PgStripeIdentity,
}

impl<Teams, Roles> DomainAudit<StripeSdk> for StripeDomainAudit<Teams, Roles>
where
    Teams: TeamRepository<stripe_sdk_types::StripeSdk>,
    Roles: UserRolesAndPermissionsService,
{
    async fn check(
        &self,
        subscription: &SubscriptionFacts,
        last_invoice_failed: bool,
    ) -> Result<Vec<Mismatch>, rootcause::Report> {
        // A failed payment revokes access while Stripe may still show the
        // subscription live.
        let pays = subscription.is_live() && !last_invoice_failed;
        let found = match subscription.team_id {
            Some(team_id) => self.check_team(team_id, subscription, pays).await,
            None => self.check_personal(subscription, pays).await,
        };
        // One unreadable team or account never stops the sweep; it is
        // recorded as unchecked, not as verified.
        Ok(match found {
            Ok(found) => found.into_iter().collect(),
            Err(error) => {
                tracing::warn!(
                    subscription_id = %subscription.id,
                    error = ?error,
                    "stripe audit could not read domain state"
                );
                vec![Mismatch {
                    kind: MismatchKind::Unchecked,
                    object_id: subscription.id.to_string(),
                    stripe_value: Some(
                        serde_json::json!({ "status": subscription.status.as_str() }),
                    ),
                    macro_value: None,
                }]
            }
        })
    }
}

impl<Teams, Roles> StripeDomainAudit<Teams, Roles>
where
    Teams: TeamRepository<stripe_sdk_types::StripeSdk>,
    Roles: UserRolesAndPermissionsService,
{
    /// The team's current subscription must be this one while it is live,
    /// and the team pays exactly while its current subscription `pays`
    /// (live, its last payment not failed).
    async fn check_team(
        &self,
        team_id: uuid::Uuid,
        subscription: &SubscriptionFacts,
        pays: bool,
    ) -> anyhow::Result<Option<Mismatch>> {
        let bound = self
            .teams
            .get_team_subscription_id(&team_id)
            .await
            .map_err(|error| anyhow::anyhow!("{error:?}"))?;
        let is_current = bound.as_ref() == Some(&subscription.id);
        if !is_current && !subscription.is_live() {
            return Ok(None);
        }
        let paying = self
            .teams
            .get_team_payment_status(&team_id)
            .await
            .map_err(|error| anyhow::anyhow!("{error:?}"))?;
        if is_current && paying == pays {
            return Ok(None);
        }
        Ok(Some(Mismatch {
            kind: MismatchKind::TeamBilling,
            object_id: subscription.id.to_string(),
            stripe_value: Some(serde_json::json!({
                "team_id": team_id,
                "status": subscription.status.as_str(),
            })),
            macro_value: Some(serde_json::json!({
                "subscription_id": bound.map(|id| id.to_string()),
                "paying": paying,
            })),
        }))
    }

    /// A paying personal subscription's account holds the subscriber role.
    async fn check_personal(
        &self,
        subscription: &SubscriptionFacts,
        pays: bool,
    ) -> anyhow::Result<Option<Mismatch>> {
        if !pays {
            return Ok(None);
        }
        let Some(user) = self
            .identity
            .user_for_customer(&subscription.customer)
            .await?
        else {
            return Ok(None);
        };
        let roles = self
            .roles
            .get_user_roles(&user)
            .await
            .map_err(|error| anyhow::anyhow!("{error:?}"))?;
        if roles.contains(&RoleId::ProfessionalSubscriber) {
            return Ok(None);
        }
        Ok(Some(Mismatch {
            kind: MismatchKind::PersonalPlan,
            object_id: subscription.id.to_string(),
            stripe_value: Some(serde_json::json!({ "status": subscription.status.as_str() })),
            macro_value: Some(serde_json::json!({ "professional_subscriber": false })),
        }))
    }
}
