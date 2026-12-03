//! Stopping a live call's recording, and confirming that it stopped.
//!
//! A stop is first requested: `calls.recording_stopped_at` is stamped, which
//! drops later transcript segments and keeps anything from starting to record
//! the call. It is confirmed (`recording_stop_confirmed_at`) only once the
//! recorder and transcriber have stopped, and only then do clients say the
//! recording stopped. A stop that fails stays unconfirmed: whoever pressed it
//! can press it again, and the stale call sweeper retries it every round.
//!
//! A recorder or transcriber that starts as the recording stops is stopped as
//! it starts. When that fails it requests the stop again, which drops the
//! confirmation and moves the stamp, so a stop that read the older stamp cannot
//! confirm it. A stop confirmed before the late starter showed up may already
//! have told the participants the recording stopped, so they are told it has
//! not (`call_recording_stop_pending`), and clients read the call again.

use std::time::Duration;

use upstream_error::{UpstreamError, UpstreamFailure};

use super::*;
use crate::domain::models::RECORDING_SERVICE;

/// How long the sweeper gives one call's recording to stop before it moves on
/// to the next. LiveKit's client sets no timeout of its own.
const RETRY_LIMIT: Duration = Duration::from_secs(15);

impl<R, C, Cn, E, N, S, Sm, V, Vr, B> CallServiceImpl<R, C, Cn, E, N, S, Sm, V, Vr, B>
where
    R: CallRepository + Clone,
    C: CallRtcClient,
    Cn: ConnectionService,
    E: EntityAccessService,
    N: NotificationIngress,
    S: RecordingStorage,
    Sm: CallSummarizer + Clone,
    V: VoipPushSender,
    Vr: VoiceRepository + Clone,
    B: MacroEventBroker + Clone,
{
    /// Stop everything that records the call, confirm the stop, and tell the
    /// participants. `stopped_by` is the person who asked; the sweeper's
    /// retries name nobody.
    #[tracing::instrument(err, skip_all, fields(%call_id, newly_stopped = tracing::field::Empty))]
    pub(super) async fn finish_recording_stop(
        &self,
        call_id: Uuid,
        stopped_by: Option<&MacroUserIdStr<'_>>,
    ) -> Result<(), CallError> {
        let stopped = self.repo.stop_call_recording(&call_id).await?;
        tracing::Span::current().record("newly_stopped", stopped.newly_stopped);
        // Every request stops both again, so a retry finishes what an earlier
        // failure left running. The recorder uploads what it captured; its
        // `egress_ended` webhook still finds the call by this id and attaches
        // the recording.
        let recorder = async {
            match &stopped.egress_id {
                Some(egress_id) => self.rtc_client.stop_egress(egress_id).await,
                None => Ok(()),
            }
        };
        let transcriber = self.rtc_client.stop_transcription_agent(&stopped.room_name);
        let (recorder, transcriber) = tokio::join!(recorder, transcriber);
        recorder.and(transcriber)?;
        let confirmed = self
            .repo
            .confirm_call_recording_stop(&call_id, stopped.requested_at)
            .await
            .map_err(|e| CallError::Internal(e.into()))?;
        if !confirmed {
            // A recorder or transcriber that started meanwhile would not stop.
            return Err(CallError::Upstream(UpstreamError {
                service: RECORDING_SERVICE,
                failure: UpstreamFailure::Unavailable,
            }));
        }
        self.send_call_participant_event(
            &call_id,
            "call_recording_stopped",
            &serde_json::json!({
                "call_id": call_id,
                "channel_id": stopped.channel_id,
                "stopped_by": stopped_by,
            }),
        )
        .await;
        Ok(())
    }

    /// Stop again each recording whose stop is not confirmed. One call's
    /// failure, or a stop that never answers, does not hold up the rest; it is
    /// retried next round.
    #[tracing::instrument(err, skip_all, fields(unconfirmed = tracing::field::Empty))]
    pub(super) async fn retry_unconfirmed_recording_stops(&self) -> Result<(), CallError> {
        let call_ids = self
            .repo
            .list_unconfirmed_recording_stops()
            .await
            .map_err(|e| CallError::Internal(e.into()))?;
        tracing::Span::current().record("unconfirmed", call_ids.len());
        for call_id in call_ids {
            match tokio::time::timeout(RETRY_LIMIT, self.finish_recording_stop(call_id, None)).await
            {
                Ok(Ok(())) => {}
                Ok(Err(error)) => {
                    tracing::warn!(%call_id, error = ?error, "failed to stop a call's recording again");
                }
                Err(_) => {
                    tracing::warn!(%call_id, "stopping a call's recording again timed out");
                }
            }
        }
        Ok(())
    }
}

/// Stop a recorder that must not keep recording the call. One that won't stop
/// asks for the call's recording to be stopped again, if it was stopped.
pub(super) async fn stop_late_recorder<R, C, Cn>(
    repo: &R,
    rtc: &C,
    connections: &Cn,
    call_id: &Uuid,
    egress_id: &str,
) where
    R: CallRepository,
    C: CallRtcClient,
    Cn: ConnectionService,
{
    if let Err(error) = rtc.stop_egress(egress_id).await {
        tracing::error!(error=?error, "failed to stop late meeting recording");
        request_recording_stop_again(repo, connections, call_id).await;
    }
}

/// Take a transcription agent dispatched as the recording stopped out of the
/// room. One that won't leave asks for the stop again.
pub(super) async fn stop_late_transcriber<R, C, Cn>(
    repo: &R,
    rtc: &C,
    connections: &Cn,
    call_id: &Uuid,
    room_name: &str,
) where
    R: CallRepository,
    C: CallRtcClient,
    Cn: ConnectionService,
{
    if let Err(error) = rtc.stop_transcription_agent(room_name).await {
        tracing::error!(error=?error, "failed to stop late transcription agent");
        request_recording_stop_again(repo, connections, call_id).await;
    }
}

/// Ask for the recording to be stopped again, then tell the participants it
/// has not stopped, so clients that show it stopped read the call again and
/// offer the stop.
async fn request_recording_stop_again<R: CallRepository, Cn: ConnectionService>(
    repo: &R,
    connections: &Cn,
    call_id: &Uuid,
) {
    let requested = repo
        .request_call_recording_stop_again(call_id)
        .await
        .inspect_err(
            |error| tracing::error!(error=?error, "failed to ask for the recording to stop again"),
        )
        .unwrap_or(false);
    if requested {
        send_participant_event(
            repo,
            connections,
            call_id,
            "call_recording_stop_pending",
            &serde_json::json!({ "call_id": call_id }),
        )
        .await;
    }
}
