//! [`TeamSubscriptionTerms`] on the team service: resolves the team's
//! subscription and reads its terms.

use macro_event_broker_core::MacroEventBroker;
use notification_core::service::NotificationIngress;
use roles_and_permissions_core::port::UserRolesAndPermissionsService;

use super::TeamServiceImpl;
use crate::{
    contacts_enqueuer::ContactsEnqueuer,
    crm_enqueuer::CrmEnqueuer,
    customer_repo::CustomerRepository,
    model::SubscriptionTerms,
    open_seat_release::OpenSeatRelease,
    owned_entity_cleanup::OwnedEntityCleanup,
    subscription_terms::{TeamSubscriptionError, TeamSubscriptionTerms},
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
    TeamSubscriptionTerms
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
    async fn team_subscription_terms(
        &self,
        team_id: &uuid::Uuid,
    ) -> Result<SubscriptionTerms, TeamSubscriptionError> {
        let subscription = self.team_subscription(team_id).await?;
        Ok(self
            .customer_repository
            .subscription_terms(&subscription)
            .await?)
    }
}
