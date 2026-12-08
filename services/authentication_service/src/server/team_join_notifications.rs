use std::{sync::Arc, time::Duration};

use futures::future::join_all;
use tokio::time::{MissedTickBehavior, interval, timeout};

use crate::api::context::TeamsServiceType;

pub(super) async fn run(teams: Arc<TeamsServiceType>) {
    let mut ticks = interval(Duration::from_secs(2));
    ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        ticks.tick().await;
        let batch = match teams.claim_join_notifications().await {
            Ok(batch) => batch,
            Err(error) => {
                tracing::error!(?error, "could not claim team join notifications");
                continue;
            }
        };

        join_all(batch.into_iter().map(|claimed| async {
            let notification_id = claimed.join.id;
            // Finish within the database lease. A cancellation or an
            // ambiguous SQS response leaves the same notification id to retry.
            match timeout(
                Duration::from_secs(25),
                teams.deliver_join_notification(claimed),
            )
            .await
            {
                Ok(Ok(())) => {}
                Ok(Err(error)) => {
                    tracing::error!(?error, %notification_id, "team join notification will be retried");
                }
                Err(error) => {
                    tracing::error!(?error, %notification_id, "team join notification attempt timed out");
                }
            }
        }))
        .await;
    }
}
