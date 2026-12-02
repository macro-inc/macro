//! A call's owner decides whether it is recorded: the person who starts a
//! channel call, or the person who organized a meeting. Their choices are read
//! when the call starts and kept on it, so a change mid-call never hides a
//! running recording from people who join later.

use super::*;
use crate::domain::models::CallRecordingSettings;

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
    /// they are joining: whether it is recorded, and whether they must agree
    /// before publishing anything. The owner set that policy, so they are
    /// never asked.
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
        Ok(ParticipantRecording {
            recording_enabled: recording.recording_enabled,
            consent_required: recording.asks_consent() && call.created_by != participant,
        })
    }
}

/// How a call's recording applies to one participant joining it.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct ParticipantRecording {
    pub recording_enabled: bool,
    pub consent_required: bool,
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
        rtc.dispatch_transcription_agent(&call.room_name)
            .await
            .inspect_err(
                |error| tracing::error!(error=?error, "failed to dispatch transcription agent"),
            )
            .ok();
    };
    let recorder = meetings::start_meeting_recording(repo, rtc, call.id, &call.room_name, config);
    tokio::join!(transcription, recorder);
}
