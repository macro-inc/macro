//! Tells the managed person, in-app and by email, through the notification
//! ingress.

use std::collections::HashSet;
use std::sync::Arc;

use channels_core::models::{ChannelSender, GetOrCreateDmRequest};
use channels_core::ports::ChannelService;
use entity_kind::EntityType;
use model_notifications::{AccountManagerNoticeMetadata, AccountManagerNoticeStage};
use notification_core::models::SendNotificationRequestBuilder;
use notification_core::service::NotificationIngress;
use service_urls::AppServiceUrl;
use uuid::Uuid;

use account_manager_core::models::{AccountManagerNotice, AccountManagerNoticeKind};
use account_manager_core::ports::AccountManagerNotifier;

/// The namespace notice ids are derived in, so a retried notice creates the
/// same notification. Fixed forever.
const NOTIFICATION_ID_NAMESPACE: Uuid = Uuid::from_u128(0x6163_636f_756e_742d_6d61_6e61_6765_7272);

/// [`AccountManagerNotifier`] over the notification ingress. A notice is
/// filed under the pair's DM, where the request card was posted, so it lists
/// in the person's notifications inbox; the ingress ignores that DM's mute
/// for it.
pub struct IngressAccountManagerNotifier<Ingress, C> {
    ingress: Arc<Ingress>,
    channels: Arc<C>,
    app_url: AppServiceUrl,
}

impl<Ingress, C> IngressAccountManagerNotifier<Ingress, C> {
    /// Send through `ingress`, filing under DMs from `channels` and linking
    /// emails to the app at `app_url`.
    pub fn new(ingress: Arc<Ingress>, channels: Arc<C>, app_url: AppServiceUrl) -> Self {
        Self {
            ingress,
            channels,
            app_url,
        }
    }
}

fn stage(kind: AccountManagerNoticeKind) -> AccountManagerNoticeStage {
    match kind {
        AccountManagerNoticeKind::Approved => AccountManagerNoticeStage::Approved,
        AccountManagerNoticeKind::Claimed => AccountManagerNoticeStage::Claimed,
        AccountManagerNoticeKind::FirstUsed => AccountManagerNoticeStage::FirstUsed,
    }
}

/// The same for every delivery of one grant's stage.
pub fn notification_id(grant_id: Uuid, kind: AccountManagerNoticeKind) -> Uuid {
    let stage = match kind {
        AccountManagerNoticeKind::Approved => "approved",
        AccountManagerNoticeKind::Claimed => "claimed",
        AccountManagerNoticeKind::FirstUsed => "first_used",
    };
    Uuid::new_v5(
        &NOTIFICATION_ID_NAMESPACE,
        format!("{grant_id}:{stage}").as_bytes(),
    )
}

impl<Ingress, C> AccountManagerNotifier for IngressAccountManagerNotifier<Ingress, C>
where
    Ingress: NotificationIngress,
    C: ChannelService,
{
    async fn notify(&self, notice: &AccountManagerNotice) -> Result<(), rootcause::Report> {
        let dm = self
            .channels
            .get_or_create_dm(
                ChannelSender::new_from_user(notice.manager_user_id.clone()),
                GetOrCreateDmRequest {
                    recipient_id: ChannelSender::new_from_user(notice.managed_user_id.clone()),
                },
            )
            .await
            .map_err(|error| rootcause::report!("could not open the DM: {error:?}"))?;
        let settings_url = format!(
            "{}/app/settings/account-managers",
            self.app_url.as_ref().trim_end_matches('/')
        );
        let request = SendNotificationRequestBuilder {
            notification_entity: EntityType::Channel.with_entity_string(dm.channel_id.to_string()),
            secondary_notification_entity: None,
            notification: AccountManagerNoticeMetadata {
                grant_id: notice.grant_id,
                stage: stage(notice.kind),
                manager_name: notice.manager_name.clone(),
                settings_url: Some(settings_url),
            },
            sender_id: Some(notice.manager_user_id.clone()),
            recipient_ids: HashSet::from([notice.managed_user_id.clone()]),
        }
        .into_request_with_id(notification_id(notice.grant_id, notice.kind))
        .with_apns()
        .with_conn_gateway()
        .with_email();
        self.ingress
            .send_notification(request)
            .await
            .map_err(|error| error.into_dynamic())?;
        Ok(())
    }
}
