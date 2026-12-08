//! [`TeamBilling`] on the team service: reads enterprise billing
//! status or the team's subscription status.

use macro_event_broker_core::MacroEventBroker;
use notification_core::service::NotificationIngress;
use roles_and_permissions_core::port::UserRolesAndPermissionsService;

use super::TeamServiceImpl;
use crate::{
    contacts_enqueuer::ContactsEnqueuer,
    crm_enqueuer::CrmEnqueuer,
    customer_repo::CustomerRepository,
    open_seat_release::OpenSeatRelease,
    owned_entity_cleanup::OwnedEntityCleanup,
    subscription_terms::{TeamBilling, TeamBillingStatus, TeamSubscriptionError},
    team_analytics::TeamAnalytics,
    team_channels::TeamChannels,
    team_crm_settings_repo::TeamCrmSettingsRepository,
    team_repo::TeamRepository,
};

impl<Provider: stripe_provider::StripeTypes, TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR, OEC>
    TeamServiceImpl<Provider, TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR, OEC>
where
    TR: TeamRepository<Provider>,
    CR: CustomerRepository<Provider>,
    CS: TeamChannels,
    URPS: UserRolesAndPermissionsService,
    NI: NotificationIngress,
    CE: CrmEnqueuer,
    TCRMS: TeamCrmSettingsRepository,
    TA: TeamAnalytics,
    CNE: ContactsEnqueuer,
    EB: MacroEventBroker,
    OSR: OpenSeatRelease,
    OEC: OwnedEntityCleanup,
{
    async fn team_subscription(
        &self,
        team_id: &uuid::Uuid,
    ) -> Result<Provider::SubscriptionId, TeamSubscriptionError> {
        match self.team_repository.get_team_subscription_id(team_id).await {
            Ok(Some(subscription)) => Ok(subscription),
            // A deleted team's subscription was canceled with it.
            Ok(None) | Err(crate::model::TeamError::TeamDoesNotExist) => {
                Err(TeamSubscriptionError::NoSubscription)
            }
            Err(error) => Err(error.into()),
        }
    }
}

impl<Provider: stripe_provider::StripeTypes, TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR, OEC>
    TeamBilling
    for TeamServiceImpl<Provider, TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR, OEC>
where
    TR: TeamRepository<Provider>,
    CR: CustomerRepository<Provider>,
    CS: TeamChannels,
    URPS: UserRolesAndPermissionsService,
    NI: NotificationIngress,
    CE: CrmEnqueuer,
    TCRMS: TeamCrmSettingsRepository,
    TA: TeamAnalytics,
    CNE: ContactsEnqueuer,
    EB: MacroEventBroker + Clone,
    OSR: OpenSeatRelease,
    OEC: OwnedEntityCleanup,
{
    #[tracing::instrument(skip(self), err)]
    async fn team_billing_status(
        &self,
        team_id: &uuid::Uuid,
    ) -> Result<TeamBillingStatus, TeamSubscriptionError> {
        match self
            .team_repository
            .get_team_enterprise_status(team_id)
            .await
        {
            Ok(true) => return Ok(TeamBillingStatus::Enterprise),
            Ok(false) => {}
            Err(crate::model::TeamError::TeamDoesNotExist) => {
                return Err(TeamSubscriptionError::NoSubscription);
            }
            Err(error) => return Err(error.into()),
        }

        let subscription = self.team_subscription(team_id).await?;
        let status = self
            .customer_repository
            .subscription_status(&subscription)
            .await?;
        Ok(TeamBillingStatus::Subscription(status))
    }
}
