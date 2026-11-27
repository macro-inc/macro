//! [`TeamSubscriptionItems`] on the team service: resolves the team's
//! subscription and serializes item changes with seat changes.

use macro_event_broker_core::MacroEventBroker;
use notification_core::service::NotificationIngress;
use roles_and_permissions_core::port::UserRolesAndPermissionsService;

use super::TeamServiceImpl;
use crate::{
    contacts_enqueuer::ContactsEnqueuer,
    crm_enqueuer::CrmEnqueuer,
    customer_repo::CustomerRepository,
    model::{
        ComputerPurchaseCredit, ItemChangeSettlement, ItemChangeStatus, ItemProration,
        ItemQuantityChange, ItemRemoval, PaymentTerms, PriceInfo, ProratedCharge,
        SubscriptionItemView, SubscriptionTerms,
    },
    open_seat_release::OpenSeatRelease,
    owned_entity_cleanup::OwnedEntityCleanup,
    subscription_items::{TeamSubscriptionItems, TeamSubscriptionItemsError},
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
    ) -> Result<Provider::SubscriptionId, TeamSubscriptionItemsError> {
        match self.team_repository.get_team_subscription_id(team_id).await {
            Ok(Some(subscription)) => Ok(subscription),
            // A deleted team's subscription was canceled with it.
            Ok(None) | Err(crate::model::TeamError::TeamDoesNotExist) => {
                Err(TeamSubscriptionItemsError::NoSubscription)
            }
            Err(error) => Err(error.into()),
        }
    }
}

impl<Provider: stripe_provider::StripeTypes, TR, CR, CS, URPS, NI, CE, TCRMS, TA, CNE, EB, OSR, OEC>
    TeamSubscriptionItems<Provider>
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
    async fn replay_subscription_item_change(
        &self,
        idempotency_key: &str,
    ) -> Result<bool, TeamSubscriptionItemsError> {
        Ok(self
            .customer_repository
            .replay_item_change(idempotency_key)
            .await?)
    }

    #[tracing::instrument(skip(self, changes), fields(changes = changes.len()), err)]
    async fn change_team_subscription_items(
        &self,
        team_id: &uuid::Uuid,
        changes: Vec<ItemQuantityChange<Provider>>,
        proration: ItemProration,
        idempotency_key: &str,
    ) -> Result<(), TeamSubscriptionItemsError> {
        let _billing = self.customer_repository.lock_team_billing(team_id).await?;
        let subscription = self.team_subscription(team_id).await?;
        Ok(self
            .customer_repository
            .change_item_quantities(&subscription, changes, proration, idempotency_key)
            .await?)
    }

    #[tracing::instrument(skip(self), err)]
    async fn create_computer_price(
        &self,
        base: &Provider::PriceId,
        computer_id: &str,
        idempotency_key: &str,
    ) -> Result<Provider::PriceId, TeamSubscriptionItemsError> {
        Ok(self
            .customer_repository
            .create_computer_price(base, computer_id, idempotency_key)
            .await?)
    }

    #[tracing::instrument(skip(self, extra), fields(extra = extra.len()), err)]
    async fn add_team_computer_item(
        &self,
        team_id: &uuid::Uuid,
        computer_price: &Provider::PriceId,
        computer_id: &str,
        extra: Vec<ItemQuantityChange<Provider>>,
        proration: ItemProration,
        idempotency_key: &str,
    ) -> Result<(), TeamSubscriptionItemsError> {
        let _billing = self.customer_repository.lock_team_billing(team_id).await?;
        let subscription = self.team_subscription(team_id).await?;
        Ok(self
            .customer_repository
            .add_computer_item(
                &subscription,
                computer_price,
                computer_id,
                extra,
                proration,
                idempotency_key,
            )
            .await?)
    }

    #[tracing::instrument(skip(self), err)]
    async fn remove_team_subscription_item(
        &self,
        team_id: &uuid::Uuid,
        item_id: &Provider::SubscriptionItemId,
        idempotency_key: &str,
    ) -> Result<ItemRemoval, TeamSubscriptionItemsError> {
        let _billing = self.customer_repository.lock_team_billing(team_id).await?;
        let subscription = self.team_subscription(team_id).await?;
        Ok(self
            .customer_repository
            .remove_subscription_item(&subscription, item_id, idempotency_key)
            .await?)
    }

    #[tracing::instrument(skip(self), err)]
    async fn refund_computer_purchase(
        &self,
        team_id: &uuid::Uuid,
        computer_id: computer_id::ComputerId,
        idempotency_key: &str,
    ) -> Result<Option<ComputerPurchaseCredit<Provider>>, TeamSubscriptionItemsError> {
        let _billing = self.customer_repository.lock_team_billing(team_id).await?;
        let subscription = self.team_subscription(team_id).await?;
        Ok(self
            .customer_repository
            .refund_computer_purchase(&subscription, computer_id, idempotency_key)
            .await?)
    }

    #[tracing::instrument(skip(self), err)]
    async fn team_subscription_items(
        &self,
        team_id: &uuid::Uuid,
    ) -> Result<Vec<SubscriptionItemView<Provider>>, TeamSubscriptionItemsError> {
        let subscription = self.team_subscription(team_id).await?;
        Ok(self
            .customer_repository
            .subscription_items(&subscription)
            .await?)
    }

    #[tracing::instrument(skip(self), err)]
    async fn settle_subscription_item_change(
        &self,
        team_id: &uuid::Uuid,
        idempotency_key: &str,
    ) -> Result<ItemChangeSettlement, TeamSubscriptionItemsError> {
        let fence = match self.team_subscription(team_id).await {
            Ok(subscription) => Some(subscription),
            Err(TeamSubscriptionItemsError::NoSubscription) => None,
            Err(error) => return Err(error),
        };
        Ok(self
            .customer_repository
            .settle_item_change(idempotency_key, fence.as_ref())
            .await?)
    }

    #[tracing::instrument(skip(self), err)]
    async fn subscription_item_change_status(
        &self,
        idempotency_key: &str,
    ) -> Result<Option<ItemChangeStatus>, TeamSubscriptionItemsError> {
        Ok(self
            .customer_repository
            .item_change_status(idempotency_key)
            .await?)
    }

    #[tracing::instrument(skip(self), err)]
    async fn team_subscription_terms(
        &self,
        team_id: &uuid::Uuid,
    ) -> Result<SubscriptionTerms, TeamSubscriptionItemsError> {
        let subscription = self.team_subscription(team_id).await?;
        Ok(self
            .customer_repository
            .subscription_terms(&subscription)
            .await?)
    }

    #[tracing::instrument(skip(self), err)]
    async fn team_payment_terms(
        &self,
        team_id: &uuid::Uuid,
    ) -> Result<PaymentTerms, TeamSubscriptionItemsError> {
        let subscription = self.team_subscription(team_id).await?;
        Ok(self
            .customer_repository
            .payment_terms(&subscription)
            .await?)
    }

    #[tracing::instrument(skip(self, prices), fields(prices = prices.len()), err)]
    async fn preview_item_prorations(
        &self,
        team_id: &uuid::Uuid,
        prices: &[Provider::PriceId],
    ) -> Result<Vec<ProratedCharge<Provider>>, TeamSubscriptionItemsError> {
        let subscription = self.team_subscription(team_id).await?;
        Ok(self
            .customer_repository
            .preview_prorations(&subscription, prices)
            .await?)
    }

    #[tracing::instrument(skip(self), err)]
    async fn price(
        &self,
        price_id: &Provider::PriceId,
    ) -> Result<PriceInfo, TeamSubscriptionItemsError> {
        Ok(self.customer_repository.price(price_id).await?)
    }
}
