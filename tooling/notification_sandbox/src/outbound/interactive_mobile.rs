//! Interactive (mock) and real AWS SNS mobile push sender adapters.

use notification_core::{
    models::{android::FCMMessage, apple::APNSPushNotification, mobile::MessageAttributes},
    ports::NotificationSender,
};
use notification_outbound::mobile::MobilePushAdapter;
use rootcause::Report;
use serde::Serialize;
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

use crate::core::ports::PushPromptRequest;

/// Mobile push sender that delegates interactive prompts to the foreground via a channel.
pub(crate) struct InteractiveMobileSender {
    pub(crate) prompt_tx: mpsc::UnboundedSender<PushPromptRequest>,
}

impl NotificationSender for InteractiveMobileSender {
    async fn send_ios_push_notification<T: Serialize + Send + Sync>(
        &self,
        endpoint_arn: &str,
        _notification: &APNSPushNotification<T>,
        _attributes: &MessageAttributes,
    ) -> Result<String, Report> {
        let msg_id = format!("mock-msg-{}", Uuid::now_v7());
        let (reply_tx, reply_rx) = oneshot::channel();
        self.prompt_tx
            .send(PushPromptRequest {
                endpoint_arn: endpoint_arn.to_owned(),
                message_id: msg_id.clone(),
                reply: reply_tx,
            })
            .map_err(|_| rootcause::report!("foreground prompt channel closed"))?;

        let succeeded = reply_rx
            .await
            .map_err(|_| rootcause::report!("foreground prompt reply dropped"))?;

        if succeeded {
            Ok(msg_id)
        } else {
            rootcause::bail!("Simulated push failure for {endpoint_arn}");
        }
    }

    async fn send_android_push_notification<T: Serialize + Send + Sync>(
        &self,
        _endpoint_arn: &str,
        _notification: &FCMMessage<T>,
        _attributes: &MessageAttributes,
    ) -> Result<String, Report> {
        Ok(format!("mock-msg-{}", Uuid::now_v7()))
    }
}

/// Dispatches between interactive (mock) and real AWS SNS mobile push.
pub(crate) enum SandboxMobileSender {
    Interactive(InteractiveMobileSender),
    Real(MobilePushAdapter<aws_sdk_sns::Client>),
}

impl NotificationSender for SandboxMobileSender {
    async fn send_ios_push_notification<T: Serialize + Send + Sync>(
        &self,
        endpoint_arn: &str,
        notification: &APNSPushNotification<T>,
        attributes: &MessageAttributes,
    ) -> Result<String, Report> {
        match self {
            Self::Interactive(mock) => {
                mock.send_ios_push_notification(endpoint_arn, notification, attributes)
                    .await
            }
            Self::Real(real) => {
                real.send_ios_push_notification(endpoint_arn, notification, attributes)
                    .await
            }
        }
    }

    async fn send_android_push_notification<T: Serialize + Send + Sync>(
        &self,
        endpoint_arn: &str,
        notification: &FCMMessage<T>,
        attributes: &MessageAttributes,
    ) -> Result<String, Report> {
        match self {
            Self::Interactive(mock) => {
                mock.send_android_push_notification(endpoint_arn, notification, attributes)
                    .await
            }
            Self::Real(real) => {
                real.send_android_push_notification(endpoint_arn, notification, attributes)
                    .await
            }
        }
    }
}
