//! A call's owner decides whether it is recorded: the person who starts a
//! channel call, or the person who organized a meeting. Their choices are read
//! when the call starts and kept on it, so a change mid-call never hides a
//! running recording from people who join later.

use super::*;
use anyhow::Context;

use crate::domain::models::{
    CallRecordingDiscarded, CallRecordingResumed, CallRecordingSettings, CallRecordingState,
    CallRecordingStopped, DiscardedPartFiles, RecordingPartStarted, ResumedCallRecording,
};
use tracing::Instrument;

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
    /// agree before publishing anything, and whether they may stop or resume
    /// it. The owner set that policy, so they are never asked and only they
    /// may stop or resume it; while it is stopped nobody is asked.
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
        let stopped = recording.is_stopped();
        Ok(ParticipantRecording {
            recording_enabled,
            consent_required: recording.asks_consent() && !is_owner,
            can_stop: is_owner && recording_enabled,
            stopped,
            can_resume: is_owner && stopped,
            discarded: recording.is_discarded(),
        })
    }

    /// The live call `call_id` and its recording, when `actor` owns it and it
    /// is recorded: only the owner may stop or resume its recording.
    async fn owned_recorded_call(
        &self,
        actor: MacroUserIdStr<'_>,
        call_id: Uuid,
        span: &tracing::Span,
    ) -> Result<(Call, CallRecordingState), CallError> {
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
                "Only the call's owner can stop or resume its recording".to_string(),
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
        Ok((call, recording))
    }

    /// Run a stop or resume of the call's recording while it holds the
    /// recording, so two never interleave: a stop listing the transcription
    /// agents could take out the one a resume just dispatched, and the later
    /// announcement must be the one that holds. The hold is let go however
    /// the change ends; a crashed one expires.
    async fn holding_recording_change<T>(
        &self,
        call_id: &Uuid,
        span: &tracing::Span,
        change: impl Future<Output = Result<T, CallError>>,
    ) -> Result<T, CallError> {
        let claimed = self
            .repo
            .claim_recording_change(call_id)
            .await
            .map_err(|e| CallError::Internal(e.into()))?;
        let Some(until) = claimed else {
            span.record("outcome", "changing");
            return Err(CallError::Conflict(
                "The call's recording is being stopped or resumed. Try again in a moment."
                    .to_string(),
            ));
        };
        let result = change.await;
        self.repo
            .release_recording_change(call_id, until)
            .await
            .inspect_err(|error| {
                tracing::warn!(error=?error, "failed to release the call's recording change")
            })
            .ok();
        result
    }

    /// Stop recording and transcribing a live call until its owner resumes
    /// it. Only the call's owner may. The stop is stored first, so a recorder
    /// or transcript segment that arrives late is refused; then the recorder
    /// and the transcription agent are stopped, and everyone in the call is
    /// told. Asking again redoes the stop steps, so a retry finishes a failed
    /// one.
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
        let (call, recording) = self.owned_recorded_call(actor, call_id, &span).await?;
        self.holding_recording_change(&call_id, &span, async {
            self.stop_held(&call, recording.stopped_at.is_some(), &span)
                .await
        })
        .await
    }

    async fn stop_held(
        &self,
        call: &Call,
        already_stopped: bool,
        span: &tracing::Span,
    ) -> Result<CallRecordingStopped, CallError> {
        let call_id = call.id;
        let stopped = self
            .repo
            .mark_recording_stopped(&call_id)
            .await
            .map_err(|e| CallError::Internal(e.into()))?
            .ok_or_else(|| CallError::NotFound("call".to_string()))?;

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

    /// Stop recording and transcribing a live call, and delete everything
    /// recorded and transcribed so far, so none of it is kept or shared: a
    /// stop that also deletes. Only the call's owner may. The stop's own
    /// steps run first (stored, recorder and agent stopped, everyone told),
    /// then the discard is stored, which forgets every part's recording and
    /// deletes the transcript: a recorder that finishes later has its file
    /// deleted, never attached, and a transcript segment that began before
    /// it is refused. Then the stored files are deleted and everyone is told
    /// the recording was discarded. The call is then stopped like any other,
    /// and the owner may resume it. Asking again answers with the first
    /// discard and redoes its steps, so a retry finishes a failed one.
    #[tracing::instrument(
        name = "call.discard_recording",
        err,
        skip_all,
        fields(
            call.id = %call_id,
            outcome = tracing::field::Empty,
            recording.parts = tracing::field::Empty,
            recording.transcript_segments = tracing::field::Empty,
            recording.files = tracing::field::Empty,
            recording.files_failed = tracing::field::Empty,
            recording.announced = tracing::field::Empty,
        )
    )]
    pub(super) async fn discard_recording(
        &self,
        actor: MacroUserIdStr<'_>,
        call_id: Uuid,
    ) -> Result<CallRecordingDiscarded, CallError> {
        let span = tracing::Span::current();
        let (call, recording) = self.owned_recorded_call(actor, call_id, &span).await?;
        self.holding_recording_change(&call_id, &span, async {
            self.stop_before_discard(&call, recording.stopped_at.is_some(), &span)
                .await?;
            self.discard_held(&call, &span).await
        })
        .await
    }

    /// The stop's own steps, in their own span so the discard's fields keep
    /// what the discard did. A recorder or agent that would not stop fails
    /// the discard before anything is deleted, as it fails a stop, and the
    /// owner retries.
    async fn stop_before_discard(
        &self,
        call: &Call,
        already_stopped: bool,
        span: &tracing::Span,
    ) -> Result<(), CallError> {
        let stop_span = tracing::info_span!(
            "call.discard_recording.stop",
            call.id = %call.id,
            outcome = tracing::field::Empty,
            recording.egress = tracing::field::Empty,
            recording.transcription = tracing::field::Empty,
            recording.announced = tracing::field::Empty,
        );
        let stopped = self
            .stop_held(call, already_stopped, &stop_span)
            .instrument(stop_span.clone())
            .await;
        if stopped.is_err() {
            span.record("outcome", "not_stopped");
        }
        stopped.map(drop)
    }

    async fn discard_held(
        &self,
        call: &Call,
        span: &tracing::Span,
    ) -> Result<CallRecordingDiscarded, CallError> {
        let call_id = call.id;
        let discarded = self
            .repo
            .discard_recording(&call_id)
            .await
            .map_err(|e| CallError::Internal(e.into()))?
            .ok_or_else(|| CallError::NotFound("call".to_string()))?;
        span.record("recording.parts", discarded.parts);
        span.record(
            "recording.transcript_segments",
            discarded.transcript_segments,
        );
        let files = self.delete_discarded_files_now(&discarded.files).await;
        span.record("recording.files", files.deleted);
        span.record("recording.files_failed", files.failed);

        let announced = self
            .rtc_client
            .announce_recording_discarded(&call.room_name)
            .await
            .inspect_err(|error| {
                tracing::warn!(error=?error, "failed to tell the call's room its recording was discarded")
            })
            .is_ok();
        span.record("recording.announced", announced);
        self.send_call_participant_event(
            &call_id,
            RECORDING_DISCARDED_EVENT,
            &serde_json::json!({
                "call_id": call_id,
                "channel_id": call.channel_id,
                "discarded_at": discarded.discarded_at,
            }),
        )
        .await;

        // A file that could not be deleted stays pending on its part, and
        // the call sweeper deletes it; the record keeps none of them.
        let outcome = match (files.failed > 0, discarded.newly_discarded) {
            (true, _) => "files_pending",
            (false, true) => "discarded",
            (false, false) => "already_discarded",
        };
        span.record("outcome", outcome);
        Ok(CallRecordingDiscarded {
            call_id,
            discarded_at: discarded.discarded_at,
        })
    }

    /// Delete a discard's files now; whatever fails the sweeper retries.
    async fn delete_discarded_files_now(
        &self,
        files: &[DiscardedPartFiles],
    ) -> DeletedRecordingFiles {
        delete_discarded_files(&self.repo, &self.recording_storage, files).await
    }

    /// Delete the files of discarded stretches whose delete has not
    /// succeeded yet, of any call, a batch each sweep: what a discard or a
    /// late recorder could not delete is retried here until it is gone.
    #[tracing::instrument(
        name = "call.sweep_discarded_files",
        err,
        skip_all,
        fields(
            recording.parts = tracing::field::Empty,
            recording.files = tracing::field::Empty,
            recording.files_failed = tracing::field::Empty,
        )
    )]
    pub(super) async fn sweep_discarded_files(&self) -> Result<(), CallError> {
        let pending = self
            .repo
            .list_discarded_files(DISCARDED_FILES_SWEEP_BATCH)
            .await
            .map_err(|e| CallError::Internal(e.into()))?;
        let span = tracing::Span::current();
        span.record("recording.parts", pending.len());
        let files = delete_discarded_files(&self.repo, &self.recording_storage, &pending).await;
        span.record("recording.files", files.deleted);
        span.record("recording.files_failed", files.failed);
        Ok(())
    }

    /// Resume recording and transcribing a live call its owner stopped, from
    /// now on, in a new part with its own recorder; what was said while it
    /// was stopped stays out of the record. Only the call's owner may.
    ///
    /// Everyone is told first, and only then are the recorder and the
    /// transcription agent started: when the owner asks people to agree
    /// before they are recorded, a participant who never agreed unpublishes
    /// on the announcement, while the recorder and agent take seconds to
    /// join. A resume that fails once the part opened puts the call back to
    /// stopped and tells everyone so, and the owner may resume again.
    /// Resuming a call that records already answers with the same resume,
    /// announces it again, and starts only what didn't start.
    #[tracing::instrument(
        name = "call.resume_recording",
        err,
        skip_all,
        fields(
            call.id = %call_id,
            outcome = tracing::field::Empty,
            recording.part = tracing::field::Empty,
            recording.egress = tracing::field::Empty,
            recording.transcription = tracing::field::Empty,
            recording.announced = tracing::field::Empty,
        )
    )]
    pub(super) async fn resume_recording(
        &self,
        actor: MacroUserIdStr<'_>,
        call_id: Uuid,
    ) -> Result<CallRecordingResumed, CallError> {
        let span = tracing::Span::current();
        let (call, recording) = self.owned_recorded_call(actor, call_id, &span).await?;
        if recording.periods.is_empty() && recording.stopped_at.is_none() {
            span.record("outcome", "never_stopped");
            return Err(CallError::Conflict(
                "This call's recording isn't stopped".to_string(),
            ));
        }
        self.holding_recording_change(&call_id, &span, async {
            self.resume_held(&call, recording.settings, &span).await
        })
        .await
    }

    async fn resume_held(
        &self,
        call: &Call,
        settings: CallRecordingSettings,
        span: &tracing::Span,
    ) -> Result<CallRecordingResumed, CallError> {
        let call_id = call.id;
        let resumed = self
            .repo
            .resume_recording(&call_id)
            .await
            .map_err(|e| CallError::Internal(e.into()))?
            .ok_or_else(|| CallError::NotFound("call".to_string()))?;
        let (part, newly_resumed) = match resumed {
            ResumedCallRecording::Resumed(part) => (part, true),
            ResumedCallRecording::AlreadyRecording(part) => (part, false),
            ResumedCallRecording::NeverStopped => {
                span.record("outcome", "never_stopped");
                return Err(CallError::Conflict(
                    "This call's recording isn't stopped".to_string(),
                ));
            }
        };
        span.record("recording.part", part.part_index);

        // Whatever fails after the part opened, the call goes back to
        // stopped, so nobody is told it records while nothing does, and the
        // owner is offered Resume again.
        let started = self
            .start_resumed_part(call, settings, &part, newly_resumed, span)
            .await;
        if let Err(error) = started {
            self.roll_back_resume(call).await;
            return Err(error);
        }

        span.record(
            "outcome",
            if newly_resumed {
                "resumed"
            } else {
                "already_recording"
            },
        );
        Ok(CallRecordingResumed {
            call_id,
            resumed_at: part.started_at,
        })
    }

    /// Tell the room the recording resumed, then start the part's recorder
    /// and transcription agent. Tell the room before anything captures it:
    /// guests and Macro participants alike learn it from the room's metadata,
    /// and someone who never agreed must know to unpublish first.
    async fn start_resumed_part(
        &self,
        call: &Call,
        settings: CallRecordingSettings,
        part: &RecordingPartStarted,
        newly_resumed: bool,
        span: &tracing::Span,
    ) -> Result<(), CallError> {
        let call_id = call.id;
        let consent_required = settings.asks_consent();
        let announced = self
            .rtc_client
            .announce_recording_resumed(&call.room_name, consent_required)
            .await
            .inspect_err(|error| {
                tracing::error!(error=?error, "failed to tell the call's room its recording resumed")
            })
            .is_ok();
        span.record("recording.announced", announced);
        if !announced {
            span.record("outcome", "not_announced");
            return Err(CallError::Internal(anyhow::anyhow!(
                "failed to tell the call's room its recording resumed"
            )));
        }
        self.send_call_participant_event(
            &call_id,
            RECORDING_RESUMED_EVENT,
            &serde_json::json!({
                "call_id": call_id,
                "channel_id": call.channel_id,
                "resumed_at": part.started_at,
                "consent_required": consent_required,
            }),
        )
        .await;

        // A part with a recorder started its media on an earlier ask.
        let media_started = part.egress_id.is_some();
        let egress = async {
            if media_started {
                return Ok("kept");
            }
            start_part_recorder(
                &self.repo,
                self.rtc_client.as_ref(),
                call,
                part.part_index,
                self.egress_s3_config.as_ref(),
            )
            .await
        };
        let transcription = async {
            if media_started {
                return Ok("kept");
            }
            // An earlier ask that started the agent but not the recorder
            // left an agent behind; take it out so only one transcribes.
            if !newly_resumed {
                self.rtc_client.stop_transcription(&call.room_name).await?;
            }
            self.rtc_client
                .dispatch_transcription_agent(&call.room_name)
                .await
                .map(|()| "dispatched")
        };
        let (egress, transcription) = tokio::join!(egress, transcription);
        span.record(
            "recording.egress",
            egress.as_ref().map_or("failed", |outcome| *outcome),
        );
        span.record(
            "recording.transcription",
            transcription.as_ref().map_or("failed", |outcome| *outcome),
        );
        if egress.is_err() || transcription.is_err() {
            span.record("outcome", "media_not_started");
        }
        egress
            .context("failed to start the call's recorder")
            .map_err(CallError::Internal)?;
        transcription
            .context("failed to start the call's transcription")
            .map_err(CallError::Internal)?;
        Ok(())
    }

    /// Put a call whose resume failed back to stopped with the stop's own
    /// steps: the part just opened closes, whatever of its media started is
    /// stopped, and the room and everyone in it are told. Its own span, so
    /// the resume's fields keep what the resume did. A rollback that fails
    /// is logged; the resume's error is what the owner hears.
    async fn roll_back_resume(&self, call: &Call) {
        let span = tracing::info_span!(
            "call.resume_recording.roll_back",
            call.id = %call.id,
            outcome = tracing::field::Empty,
            recording.egress = tracing::field::Empty,
            recording.transcription = tracing::field::Empty,
            recording.announced = tracing::field::Empty,
        );
        self.stop_held(call, false, &span)
            .instrument(span.clone())
            .await
            .inspect_err(|error| {
                tracing::error!(error=?error, "failed to put a call whose resume failed back to stopped")
            })
            .ok();
    }
}

/// Start the recorder of a resumed part and attach it to the part. One that
/// can't be attached, because the owner stopped the recording again or the
/// call ended first, is stopped, so nothing it captured reaches the record.
async fn start_part_recorder<R: CallRepository, C: CallRtcClient>(
    repo: &R,
    rtc: &C,
    call: &Call,
    part_index: i16,
    config: Option<&EgressS3Config>,
) -> anyhow::Result<&'static str> {
    let Some(config) = config else {
        return Ok("none");
    };
    let egress_id = rtc
        .start_room_composite_egress(&call.room_name, config)
        .await?;
    let attached = repo
        .attach_recording_part(&call.id, part_index, &egress_id)
        .await
        .inspect_err(|error| tracing::error!(error=?error, "failed to attach a part's recorder"))
        .unwrap_or(false);
    if attached {
        return Ok("started");
    }
    rtc.stop_egress(&egress_id)
        .await
        .context("failed to stop a part's recorder that could not be attached")?;
    Ok("refused")
}

/// How many discarded stretches one sweep deletes the files of at most.
const DISCARDED_FILES_SWEEP_BATCH: i64 = 100;

/// Delete discarded stretches' files from storage: each recording, the
/// preview images stored next to it (derived from its key, as when a record
/// is deleted) and the one the stretch names. Each stretch whose files are
/// all gone is recorded as deleted; one with a failure stays pending for the
/// call sweeper. One failure never stops the rest.
pub(super) async fn delete_discarded_files<R: CallRepository, S: RecordingStorage>(
    repo: &R,
    storage: &S,
    parts: &[DiscardedPartFiles],
) -> DeletedRecordingFiles {
    let deletions = parts.iter().map(|part| async move {
        let mut previews: Vec<String> = part
            .recording_key
            .iter()
            .flat_map(|key| derive_preview_keys_from_recording_key(key))
            .chain(part.preview_key.iter().cloned())
            .collect();
        previews.sort();
        previews.dedup();
        let recording = part.recording_key.iter().map(|key| async move {
            storage
                .delete_recording(key)
                .await
                .inspect_err(|error| {
                    tracing::error!(error=?error, part = part.part_index, "failed to delete a discarded call recording")
                })
                .is_ok()
        });
        let previews = previews.iter().map(|key| async move {
            storage
                .delete_recording_preview(key)
                .await
                .inspect_err(|error| {
                    tracing::error!(error=?error, part = part.part_index, "failed to delete a discarded call recording's preview")
                })
                .is_ok()
        });
        let (recording, previews) = tokio::join!(
            futures::future::join_all(recording),
            futures::future::join_all(previews),
        );
        let results: Vec<bool> = recording.into_iter().chain(previews).collect();
        let deleted = results.iter().filter(|deleted| **deleted).count();
        let failed = results.len() - deleted;
        if failed == 0 {
            repo.mark_discarded_files_deleted(part)
                .await
                .inspect_err(|error| {
                    tracing::error!(error=?error, part = part.part_index, "failed to record a discarded part's files as deleted")
                })
                .ok();
        }
        DeletedRecordingFiles { deleted, failed }
    });
    futures::future::join_all(deletions).await.into_iter().fold(
        DeletedRecordingFiles {
            deleted: 0,
            failed: 0,
        },
        |total, part| DeletedRecordingFiles {
            deleted: total.deleted + part.deleted,
            failed: total.failed + part.failed,
        },
    )
}

/// The participant event that tells a live call's Macro participants its
/// recording stopped. Guests learn it from the RTC room.
pub(super) const RECORDING_STOPPED_EVENT: &str = "call_recording_stopped";

/// The participant event that tells a live call's Macro participants its
/// recording stopped and everything recorded so far was deleted. Guests
/// learn it from the RTC room.
pub(super) const RECORDING_DISCARDED_EVENT: &str = "call_recording_discarded";

/// The participant event that tells a live call's Macro participants its
/// recording resumed, and whether those who never agreed must agree first.
pub(super) const RECORDING_RESUMED_EVENT: &str = "call_recording_resumed";

/// How a call's recording applies to one participant joining it.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct ParticipantRecording {
    pub recording_enabled: bool,
    pub consent_required: bool,
    pub can_stop: bool,
    pub stopped: bool,
    pub can_resume: bool,
    pub discarded: bool,
}

/// How many discarded recording files and previews were deleted from
/// storage, and how many could not be.
#[derive(Debug, Clone, Copy)]
pub(super) struct DeletedRecordingFiles {
    pub deleted: usize,
    pub failed: usize,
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
    let transcription = dispatch_first_transcription_agent(repo, rtc, call);
    let recorder = meetings::start_meeting_recording(repo, rtc, call.id, &call.room_name, config);
    tokio::join!(transcription, recorder);
}

/// Dispatch the agent that transcribes a call from its start, holding the
/// call's recording like a stop or resume so neither runs meanwhile: a stop
/// would find no agent yet to remove, and a resume would dispatch a second
/// one. While another change holds it, or once the owner has stopped the
/// recording, that change decides the agent and none is dispatched here. A
/// failed read counts as stopped: a missed transcript costs less than
/// recording someone who said no, or transcribing everything twice.
async fn dispatch_first_transcription_agent<R: CallRepository, C: CallRtcClient>(
    repo: &R,
    rtc: &C,
    call: &Call,
) {
    let claimed = repo
        .claim_recording_change(&call.id)
        .await
        .inspect_err(|error| {
            tracing::error!(error=?error, "failed to hold the call's recording for its first agent")
        })
        .ok()
        .flatten();
    let Some(until) = claimed else {
        return;
    };

    if never_stopped(repo, call).await {
        rtc.dispatch_transcription_agent(&call.room_name)
            .await
            .inspect_err(
                |error| tracing::error!(error=?error, "failed to dispatch transcription agent"),
            )
            .ok();
    }

    repo.release_recording_change(&call.id, until)
        .await
        .inspect_err(
            |error| tracing::warn!(error=?error, "failed to release the call's recording change"),
        )
        .ok();
}

/// Whether the call records and its owner never stopped it.
async fn never_stopped<R: CallRepository>(repo: &R, call: &Call) -> bool {
    match repo.get_call_recording(&call.id).await {
        Ok(Some(recording)) => recording.is_recording() && recording.periods.is_empty(),
        Ok(None) => false,
        Err(error) => {
            tracing::error!(error=?error, "failed to read whether the call's recording stopped");
            false
        }
    }
}
