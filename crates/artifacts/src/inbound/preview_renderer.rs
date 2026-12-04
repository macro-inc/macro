//! The loop that renders due previews in the background.

use std::future::Future;
use std::time::Duration;

use chrono::Utc;
use tracing::Instrument;

use crate::domain::preview::api::PreviewRendering;

/// Render due previews until `shutdown` resolves: one round every
/// `interval`, each draining what is due in batches of `batch`, under one
/// span per round. Each process renders one page at a time; renders are
/// leased, so processes never render the same artifact at once.
pub async fn run_preview_renderer<T: PreviewRendering>(
    previews: T,
    interval: Duration,
    batch: i64,
    shutdown: impl Future<Output = ()> + Send,
) {
    let mut ticks = tokio::time::interval(interval);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut shutdown = std::pin::pin!(shutdown);
    loop {
        tokio::select! {
            _ = &mut shutdown => return,
            _ = ticks.tick() => {}
        }
        let round = tracing::info_span!(
            "artifact.preview.render_round",
            claimed = tracing::field::Empty
        );
        let claimed = async {
            let mut claimed = 0usize;
            loop {
                match previews.render_due(Utc::now(), batch).await {
                    Ok(taken) => {
                        claimed += taken;
                        if (taken as i64) < batch {
                            break;
                        }
                    }
                    Err(error) => {
                        tracing::error!(error = %error, "could not render due artifact previews");
                        break;
                    }
                }
            }
            claimed
        }
        .instrument(round.clone())
        .await;
        round.record("claimed", claimed);
    }
}
