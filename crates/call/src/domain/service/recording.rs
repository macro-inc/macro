//! A call's owner decides whether it is recorded: the person who starts a
//! channel call, or the person who organized a meeting. Their choices are read
//! when the call starts and kept on it, so a change mid-call never hides a
//! running recording from people who join later.

use super::*;
use anyhow::Context;

use crate::domain::models::{CallRecordingSettings, CallRecordingStopped};

impl<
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
> CallServiceImpl<R, C, Cn, E, N, S, Sm, V, Vr, B>
{
    /// The recording choices a new call takes from its owner.
    pub(super) async fn owner_recording_settings(
        &self,
        owner: &str,
    ) -> Result<CallRecordingSettings, CallError> {
        self.repo
            .get_recording_settings(owner)
            .await
            .map_err(|e| CallError::Internal(e.into()))
    }

    /// Whether a recorder runs for a call started with these choices.
    pub(super) fn records(&self, recording: CallRecordingSettings) -> bool {
        self.egress_s3_config.is_some() && recording.recording_enabled
    }

    /// What `participant`'s client is told about the recording of the call
    /// they are joining: whether it is recorded right now, whether they must
    /// agree before publishing anything, and whether they may stop it. The
    /// owner set that policy, so they are never asked and only they may stop
    /// it; once it has stopped nobody is asked.
    pub(super) async fn recording_for_participant(
        &self,
        call: &Call,
        participant: &str,
    ) -> Result<ParticipantRecording, CallError> {
        let recording = self
            .repo
            .get_call_recording(&call.id)
            .await
            .map_err(|e| CallError::Internal(e.into()))?;
        let Some(recording) = recording else {
            return Ok(ParticipantRecording::default());
        };
        let is_owner = call.created_by == participant;
        let recording_enabled = recording.is_recording();
        Ok(ParticipantRecording {
            recording_enabled,
            consent_required: recording.asks_consent() && !is_owner,
            can_stop: is_owner && recording_enabled,
        })
    }

    /// Stop recording and transcribing a live call for the rest of it. Only
    /// the call's owner may. The stop is stored first, so a recorder or
    /// transcript segment that arrives late is refused; then the recorder and
    /// the transcription agent are stopped, and everyone in the call is told.
    /// Asking again redoes the stop steps, so a retry finishes a failed one.
    #[tracing::instrument(
        name = "call.stop_recording",
        err,
        skip_all,
        fields(
            call.id = %call_id,
            outcome = tracing::field::Empty,
            recording.egress = tracing::field::Empty,
            recording.transcription = tracing::field::Empty,
            recording.announced = tracing::field::Empty,
        )
    )]
    pub(super) async fn stop_recording(
        &self,
        actor: MacroUserIdStr<'_>,
        call_id: Uuid,
    ) -> Result<CallRecordingStopped, CallError> {
        let span = tracing::Span::current();
        let call = self
            .repo
            .get_call_by_id(&call_id)
            .await
            .map_err(|e| CallError::Internal(e.into()))?;
        let Some(call) = call else {
            span.record("outcome", "not_live");
            return Err(CallError::NotFound("call".to_string()));
        };
        if call.created_by != actor.as_ref() {
            span.record("outcome", "not_owner");
            return Err(CallError::Forbidden(
                "Only the call's owner can stop its recording".to_string(),
            ));
        }
        let recording = self
            .repo
            .get_call_recording(&call_id)
            .await
            .map_err(|e| CallError::Internal(e.into()))?
            .ok_or_else(|| CallError::NotFound("call".to_string()))?;
        if !recording.settings.recording_enabled {
            span.record("outcome", "not_recorded");
            return Err(CallError::Conflict("This call isn't recorded".to_string()));
        }
        let stopped = self
            .repo
            .mark_recording_stopped(&call_id)
            .await
            .map_err(|e| CallError::Internal(e.into()))?
            .ok_or_else(|| CallError::NotFound("call".to_string()))?;
        let already_stopped = recording.stopped_at.is_some();

        let egress = async {
            let Some(egress_id) = stopped.egress_id.as_deref() else {
                return Ok("none");
            };
            self.rtc_client
                .stop_egress(egress_id)
                .await
                .map(|()| "stopped")
        };
        let transcription = self.rtc_client.stop_transcription(&call.room_name);
        let (egress, transcription) = tokio::join!(egress, transcription);
        span.record(
            "recording.egress",
            egress.as_ref().map_or("failed", |outcome| *outcome),
        );
        span.record(
            "recording.transcription",
            if transcription.is_ok() {
                "stopped"
            } else {
                "failed"
            },
        );
        // The stop is stored, so nothing more reaches the record; but a
        // recorder still running must not be reported as stopped. The owner
        // retries, which redoes both steps.
        if egress.is_err() || transcription.is_err() {
            span.record("outcome", "media_not_stopped");
        }
        egress
            .context("failed to stop the call's recorder")
            .map_err(CallError::Internal)?;
        transcription
            .context("failed to stop the call's transcription")
            .map_err(CallError::Internal)?;

        let announced = self
            .rtc_client
            .announce_recording_stopped(&call.room_name)
            .await
            .inspect_err(|error| {
                tracing::warn!(error=?error, "failed to tell the call's room its recording stopped")
            })
            .is_ok();
        span.record("recording.announced", announced);
        self.send_call_participant_event(
            &call_id,
            RECORDING_STOPPED_EVENT,
            &serde_json::json!({
                "call_id": call_id,
                "channel_id": call.channel_id,
                "stopped_at": stopped.stopped_at,
            }),
        )
        .await;
        span.record(
            "outcome",
            if already_stopped {
                "already_stopped"
            } else {
                "stopped"
            },
        );
        Ok(CallRecordingStopped {
            call_id,
            stopped_at: stopped.stopped_at,
        })
    }
}

/// The participant event that tells a live call's Macro participants its
/// recording stopped. Guests learn it from the RTC room.
pub(super) const RECORDING_STOPPED_EVENT: &str = "call_recording_stopped";

/// How a call's recording applies to one participant joining it.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct ParticipantRecording {
    pub recording_enabled: bool,
    pub consent_required: bool,
    pub can_stop: bool,
}

/// Start the transcription agent and the recorder for a call whose owner
/// records it; a call with recording off gets neither, so no transcript or
/// AI summary follows. Both are best effort: a failure leaves the call running.
pub(super) async fn start_recording_and_transcription<R: CallRepository, C: CallRtcClient>(
    repo: &R,
    rtc: &C,
    call: &Call,
    config: Option<&EgressS3Config>,
    recording: CallRecordingSettings,
) {
    tracing::Span::current().record("call.recording_enabled", recording.recording_enabled);
    if !recording.recording_enabled {
        return;
    }
    let transcription = async {
        let dispatched = rtc
            .dispatch_transcription_agent(&call.room_name)
            .await
            .inspect_err(
                |error| tracing::error!(error=?error, "failed to dispatch transcription agent"),
            )
            .is_ok();
        // The owner may have stopped the recording while the agent was being
        // dispatched; that stop found no agent to remove, so remove it here.
        if dispatched && stopped_since_start(repo, call).await {
            rtc.stop_transcription(&call.room_name)
                .await
                .inspect_err(|error| {
                    tracing::error!(error=?error, "failed to stop a late transcription agent")
                })
                .ok();
        }
    };
    let recorder = meetings::start_meeting_recording(repo, rtc, call.id, &call.room_name, config);
    tokio::join!(transcription, recorder);
}

/// Whether the call's owner stopped its recording, or the call ended, while
/// its media was starting. A failed read counts as stopped: a needless removal
/// costs a transcript, a missed one records someone who said no.
async fn stopped_since_start<R: CallRepository>(repo: &R, call: &Call) -> bool {
    match repo.get_call_recording(&call.id).await {
        Ok(Some(recording)) => !recording.is_recording(),
        Ok(None) => true,
        Err(error) => {
            tracing::error!(error=?error, "failed to read whether the call's recording stopped");
            true
        }
    }
}
