//! A call's owner decides whether it is recorded: the person who starts a
//! channel call, or the person who organized a meeting. Their choices are read
//! when the call starts and kept on it, so a change mid-call never hides a
//! running recording from people who join later.

use super::*;
use anyhow::Context;

use crate::domain::models::{
    CallRecordingDiscarded, CallRecordingResumed, CallRecordingSettings, CallRecordingState,
    CallRecordingStopped, DiscardedCallRecording, DiscardedPartFiles, RecordingPartStarted,
    ResumedCallRecording, StoppedCallRecording,
};
use chrono::{DateTime, Utc};
use std::time::Duration;
use tokio::sync::oneshot;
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

    /// Hold the call's recording for a stop or resume, so two never
    /// interleave: a stop listing the transcription agents could take out
    /// the one a resume just dispatched, and the later announcement must be
    /// the one that holds. A second one meanwhile gets 409.
    async fn hold_recording(
        &self,
        call: Call,
        span: &tracing::Span,
    ) -> Result<RecordingChange<R, C, Cn>, CallError> {
        let claimed = self
            .repo
            .claim_recording_change(&call.id)
            .await
            .map_err(|e| CallError::Internal(e.into()))?;
        let Some(until) = claimed else {
            span.record("outcome", "changing");
            return Err(CallError::Conflict(
                "The call's recording is being stopped or resumed. Try again in a moment."
                    .to_string(),
            ));
        };
        Ok(RecordingChange {
            repo: self.repo.clone(),
            rtc: self.rtc_client.clone(),
            connection: self.connection_service.clone(),
            egress_s3_config: self.egress_s3_config.clone(),
            call,
            until,
        })
    }

    /// Stop recording and transcribing a live call until its owner resumes
    /// it. Only the call's owner may. The stop is stored first, so a recorder
    /// or transcript segment that arrives late is refused; then everyone in
    /// the call is told while the recorder and the transcription agent stop,
    /// and the owner hears back once everyone was told (see
    /// [`RecordingChange::stop`]). Asking again redoes the stop steps.
    #[tracing::instrument(
        name = "call.stop_recording",
        err,
        skip_all,
        fields(call.id = %call_id, outcome = tracing::field::Empty)
    )]
    pub(super) async fn stop_recording(
        &self,
        actor: MacroUserIdStr<'_>,
        call_id: Uuid,
    ) -> Result<CallRecordingStopped, CallError> {
        let span = tracing::Span::current();
        let (call, recording) = self.owned_recorded_call(actor, call_id, &span).await?;
        let already_stopped = recording.stopped_at.is_some();
        let change = self.hold_recording(call, &span).await?;
        let change_span = tracing::info_span!(
            "call.recording.stop",
            call.id = %call_id,
            outcome = tracing::field::Empty,
            recording.announced = tracing::field::Empty,
            recording.egress = tracing::field::Empty,
            recording.transcription = tracing::field::Empty,
            recording.media_attempts = tracing::field::Empty,
        );
        change
            .run(change_span, move |change, answer| async move {
                change.stop(already_stopped, answer).await
            })
            .await
    }

    /// Stop recording and transcribing a live call, and delete everything
    /// recorded and transcribed so far, so none of it is kept or shared: a
    /// stop that also deletes. Only the call's owner may. The discard is
    /// stored with the stop, first, so a recorder that finishes later has
    /// its file deleted, never attached, and a transcript segment that began
    /// before it is refused; then everyone in the call is told it was
    /// discarded while the recorder and the transcription agent stop, the
    /// owner hears back once everyone was told, and the stored files are
    /// deleted (see [`RecordingChange::discard`]). The call is then stopped
    /// like any other, and the owner may resume it. Asking again answers
    /// with the first discard and redoes its steps.
    #[tracing::instrument(
        name = "call.discard_recording",
        err,
        skip_all,
        fields(call.id = %call_id, outcome = tracing::field::Empty)
    )]
    pub(super) async fn discard_recording(
        &self,
        actor: MacroUserIdStr<'_>,
        call_id: Uuid,
    ) -> Result<CallRecordingDiscarded, CallError> {
        let span = tracing::Span::current();
        let (call, _) = self.owned_recorded_call(actor, call_id, &span).await?;
        let change = self.hold_recording(call, &span).await?;
        let storage = self.recording_storage.clone();
        let change_span = tracing::info_span!(
            "call.recording.discard",
            call.id = %call_id,
            outcome = tracing::field::Empty,
            recording.parts = tracing::field::Empty,
            recording.transcript_segments = tracing::field::Empty,
            recording.announced = tracing::field::Empty,
            recording.egress = tracing::field::Empty,
            recording.transcription = tracing::field::Empty,
            recording.media_attempts = tracing::field::Empty,
            recording.files = tracing::field::Empty,
            recording.files_failed = tracing::field::Empty,
        );
        change
            .run(change_span, move |change, answer| async move {
                change.discard(storage.as_ref(), answer).await
            })
            .await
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
        let files =
            delete_discarded_files(&self.repo, self.recording_storage.as_ref(), &pending).await;
        span.record("recording.files", files.deleted);
        span.record("recording.files_failed", files.failed);
        Ok(())
    }

    /// Resume recording and transcribing a live call its owner stopped, from
    /// now on, in a new part with its own recorder; what was said while it
    /// was stopped stays out of the record. Only the call's owner may.
    ///
    /// Everyone is told first, and the owner hears back then; only then are
    /// the recorder and the transcription agent started, which take seconds
    /// (see [`RecordingChange::resume`]). Resuming a call that records
    /// already answers with the same resume, announces it again, and starts
    /// only what didn't start.
    #[tracing::instrument(
        name = "call.resume_recording",
        err,
        skip_all,
        fields(call.id = %call_id, outcome = tracing::field::Empty)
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
        let settings = recording.settings;
        let change = self.hold_recording(call, &span).await?;
        let change_span = tracing::info_span!(
            "call.recording.resume",
            call.id = %call_id,
            outcome = tracing::field::Empty,
            recording.part = tracing::field::Empty,
            recording.announced = tracing::field::Empty,
            recording.egress = tracing::field::Empty,
            recording.transcription = tracing::field::Empty,
        );
        change
            .run(change_span, move |change, answer| async move {
                change.resume(settings, answer).await
            })
            .await
    }
}

/// Where a stop or resume sends the owner's answer, once it has one.
type Answer<T> = oneshot::Sender<Result<T, CallError>>;

/// The pauses between the attempts to stop a call's media after its
/// recording stopped: five attempts within about eight seconds, well inside
/// the hold on the call's recording.
const MEDIA_STOP_RETRY_PAUSES: [Duration; 4] = [
    Duration::from_millis(500),
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
];

/// A stop or resume of a live call's recording that holds its recording.
/// It runs on a task of its own, which answers the owner as soon as the
/// change is stored and everyone was told, and goes on with the recorder
/// and the transcription agent, which take from a fraction of a second to
/// stop up to seconds to start, before it lets go of the recording. An
/// owner who stops waiting never leaves a change half done.
struct RecordingChange<R, C, Cn> {
    repo: R,
    rtc: Arc<C>,
    connection: Arc<Cn>,
    egress_s3_config: Option<EgressS3Config>,
    call: Call,
    /// When the hold on the call's recording expires.
    until: DateTime<Utc>,
}

impl<R: CallRepository + Clone, C: CallRtcClient, Cn: ConnectionService> RecordingChange<R, C, Cn> {
    /// Run `change` on its own task, inside `span`, which the request's span
    /// parents, and wait only for the answer it sends. The task lets go of
    /// the call's recording when the change is done.
    async fn run<T, F, Fut>(self, span: tracing::Span, change: F) -> Result<T, CallError>
    where
        T: Send + 'static,
        F: FnOnce(Arc<Self>, Answer<T>) -> Fut,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let held = Arc::new(self);
        let (answer, answered) = oneshot::channel();
        let work = change(held.clone(), answer);
        tokio::spawn(
            async move {
                work.await;
                held.release().await;
            }
            .instrument(span),
        );
        answered.await.unwrap_or_else(|_| {
            Err(CallError::Internal(anyhow::anyhow!(
                "the recording change ended without an answer"
            )))
        })
    }

    async fn release(&self) {
        self.repo
            .release_recording_change(&self.call.id, self.until)
            .await
            .inspect_err(|error| {
                tracing::warn!(error=?error, "failed to release the call's recording change")
            })
            .ok();
    }

    /// Store the stop, then tell everyone while the recorder and the
    /// transcription agent stop: the owner hears back once everyone was
    /// told. Nothing more reaches the record from the stored stop on, and
    /// the media stop at once rather than after the announcement.
    async fn stop(&self, already_stopped: bool, answer: Answer<CallRecordingStopped>) {
        let span = tracing::Span::current();
        let stopped = match self.store_stop().await {
            Ok(stopped) => stopped,
            Err(error) => {
                span.record("outcome", "not_stored");
                answer.send(Err(error)).ok();
                return;
            }
        };
        let call_id = self.call.id;
        let stopped_at = stopped.stopped_at;
        let announced = async {
            self.announce_stopped(stopped_at, false).await;
            answer
                .send(Ok(CallRecordingStopped {
                    call_id,
                    stopped_at,
                }))
                .ok();
        };
        let media = self.stop_media(stopped.egress_id.as_deref());
        let ((), media_stopped) = tokio::join!(announced, media);
        let outcome = match (media_stopped, already_stopped) {
            (false, _) => "media_not_stopped",
            (true, true) => "already_stopped",
            (true, false) => "stopped",
        };
        span.record("outcome", outcome);
    }

    async fn store_stop(&self) -> Result<StoppedCallRecording, CallError> {
        self.repo
            .mark_recording_stopped(&self.call.id)
            .await
            .map_err(|e| CallError::Internal(e.into()))?
            .ok_or_else(|| CallError::NotFound("call".to_string()))
    }

    /// Tell the room, which guests and Macro participants alike follow, and
    /// the Macro participants' own connections that the recording stopped,
    /// and whether it stopped because a resume failed, which the owner is
    /// told. A failure to tell is logged: the stop is stored either way.
    async fn announce_stopped(&self, stopped_at: DateTime<Utc>, resume_failed: bool) {
        let room = async {
            self.rtc
                .announce_recording_stopped(&self.call.room_name, resume_failed)
                .await
                .inspect_err(|error| {
                    tracing::warn!(error=?error, "failed to tell the call's room its recording stopped")
                })
                .is_ok()
        };
        let message = serde_json::json!({
            "call_id": self.call.id,
            "channel_id": self.call.channel_id,
            "stopped_at": stopped_at,
            "resume_failed": resume_failed,
        });
        let event = send_participant_event(
            &self.repo,
            self.connection.as_ref(),
            &self.call.id,
            RECORDING_STOPPED_EVENT,
            &message,
        );
        let (announced, ()) = tokio::join!(room, event);
        tracing::Span::current().record("recording.announced", announced);
    }

    /// Stop the recorder and the transcription agent, trying again after a
    /// pause while either fails ([`MEDIA_STOP_RETRY_PAUSES`]). The stop is
    /// stored, so nothing more reaches the record, but a recorder still
    /// running goes on writing its file, so keep at it. Answers whether both
    /// stopped; LiveKit treats stopping an ended recorder or a missing agent
    /// as done.
    async fn stop_media(&self, egress_id: Option<&str>) -> bool {
        let mut egress_stopped = egress_id.is_none();
        let mut transcription_stopped = false;
        let mut attempts: u8 = 0;
        let mut pauses = MEDIA_STOP_RETRY_PAUSES.iter();
        loop {
            attempts += 1;
            let egress = async {
                let Some(egress_id) = egress_id.filter(|_| !egress_stopped) else {
                    return true;
                };
                self.rtc
                    .stop_egress(egress_id)
                    .await
                    .inspect_err(|error| tracing::warn!(error=?error, attempts, "failed to stop the call's recorder"))
                    .is_ok()
            };
            let transcription = async {
                if transcription_stopped {
                    return true;
                }
                self.rtc
                    .stop_transcription(&self.call.room_name)
                    .await
                    .inspect_err(|error| tracing::warn!(error=?error, attempts, "failed to stop the call's transcription"))
                    .is_ok()
            };
            (egress_stopped, transcription_stopped) = tokio::join!(egress, transcription);
            if egress_stopped && transcription_stopped {
                break;
            }
            let Some(pause) = pauses.next() else {
                break;
            };
            tokio::time::sleep(*pause).await;
        }

        let span = tracing::Span::current();
        let egress = match (egress_id, egress_stopped) {
            (None, _) => "none",
            (Some(_), true) => "stopped",
            (Some(_), false) => "failed",
        };
        span.record("recording.egress", egress);
        span.record(
            "recording.transcription",
            if transcription_stopped {
                "stopped"
            } else {
                "failed"
            },
        );
        span.record("recording.media_attempts", attempts);
        let stopped = egress_stopped && transcription_stopped;
        if !stopped {
            tracing::error!(
                attempts,
                egress_stopped,
                transcription_stopped,
                "the call's media kept running after its recording stopped"
            );
        }
        stopped
    }

    /// Store the discard with its stop, then tell everyone it was discarded
    /// while the recorder and the transcription agent stop: the owner hears
    /// back once everyone was told, and is never told a plain stop first.
    /// Only then are the stored files deleted; one that fails stays pending
    /// on its part for the call sweeper, so nothing discarded is kept.
    async fn discard<S: RecordingStorage>(
        &self,
        storage: &S,
        answer: Answer<CallRecordingDiscarded>,
    ) {
        let span = tracing::Span::current();
        let discarded = match self.store_discard().await {
            Ok(discarded) => discarded,
            Err(error) => {
                span.record("outcome", "not_stored");
                answer.send(Err(error)).ok();
                return;
            }
        };
        span.record("recording.parts", discarded.parts);
        span.record(
            "recording.transcript_segments",
            discarded.transcript_segments,
        );

        let call_id = self.call.id;
        let discarded_at = discarded.discarded_at;
        let announced = async {
            self.announce_discarded(discarded_at).await;
            answer
                .send(Ok(CallRecordingDiscarded {
                    call_id,
                    discarded_at,
                }))
                .ok();
        };
        let media = self.stop_media(discarded.stopped.egress_id.as_deref());
        let ((), media_stopped) = tokio::join!(announced, media);

        let files = delete_discarded_files(&self.repo, storage, &discarded.files).await;
        span.record("recording.files", files.deleted);
        span.record("recording.files_failed", files.failed);
        let outcome = match (media_stopped, files.failed == 0, discarded.newly_discarded) {
            (false, _, _) => "media_not_stopped",
            (true, false, _) => "files_pending",
            (true, true, true) => "discarded",
            (true, true, false) => "already_discarded",
        };
        span.record("outcome", outcome);
    }

    async fn store_discard(&self) -> Result<DiscardedCallRecording, CallError> {
        self.repo
            .discard_recording(&self.call.id)
            .await
            .map_err(|e| CallError::Internal(e.into()))?
            .ok_or_else(|| CallError::NotFound("call".to_string()))
    }

    /// Tell the room and the Macro participants' own connections that the
    /// recording stopped and everything recorded so far was deleted. A
    /// failure to tell is logged: the discard is stored either way.
    async fn announce_discarded(&self, discarded_at: DateTime<Utc>) {
        let room = async {
            self.rtc
                .announce_recording_discarded(&self.call.room_name)
                .await
                .inspect_err(|error| {
                    tracing::warn!(error=?error, "failed to tell the call's room its recording was discarded")
                })
                .is_ok()
        };
        let message = serde_json::json!({
            "call_id": self.call.id,
            "channel_id": self.call.channel_id,
            "discarded_at": discarded_at,
        });
        let event = send_participant_event(
            &self.repo,
            self.connection.as_ref(),
            &self.call.id,
            RECORDING_DISCARDED_EVENT,
            &message,
        );
        let (announced, ()) = tokio::join!(room, event);
        tracing::Span::current().record("recording.announced", announced);
    }

    /// Store the resume in a new part, tell the room, then the Macro
    /// participants, and answer the owner; only then start the part's
    /// recorder and transcription agent. Tell the room before anything
    /// captures it: guests and Macro participants alike learn it from the
    /// room's metadata, and someone who never agreed must know to unpublish
    /// first, while the recorder and agent take seconds to join. A room that
    /// never heard of the resume, or media that would not start, puts the
    /// call back to stopped ([`Self::roll_back_resume`]); the owner may
    /// resume again.
    async fn resume(&self, settings: CallRecordingSettings, answer: Answer<CallRecordingResumed>) {
        let span = tracing::Span::current();
        let resumed = self
            .repo
            .resume_recording(&self.call.id)
            .await
            .map_err(|e| CallError::Internal(e.into()))
            .and_then(|resumed| resumed.ok_or_else(|| CallError::NotFound("call".to_string())));
        let (part, newly_resumed) = match resumed {
            Ok(ResumedCallRecording::Resumed(part)) => (part, true),
            Ok(ResumedCallRecording::AlreadyRecording(part)) => (part, false),
            Ok(ResumedCallRecording::NeverStopped) => {
                span.record("outcome", "never_stopped");
                answer
                    .send(Err(CallError::Conflict(
                        "This call's recording isn't stopped".to_string(),
                    )))
                    .ok();
                return;
            }
            Err(error) => {
                span.record("outcome", "not_stored");
                answer.send(Err(error)).ok();
                return;
            }
        };
        span.record("recording.part", part.part_index);

        let consent_required = settings.asks_consent();
        let announced = self
            .rtc
            .announce_recording_resumed(&self.call.room_name, consent_required)
            .await
            .inspect_err(|error| {
                tracing::error!(error=?error, "failed to tell the call's room its recording resumed")
            })
            .is_ok();
        span.record("recording.announced", announced);
        if !announced {
            span.record("outcome", "not_announced");
            self.roll_back_resume(Some(answer)).await;
            return;
        }
        send_participant_event(
            &self.repo,
            self.connection.as_ref(),
            &self.call.id,
            RECORDING_RESUMED_EVENT,
            &serde_json::json!({
                "call_id": self.call.id,
                "channel_id": self.call.channel_id,
                "resumed_at": part.started_at,
                "consent_required": consent_required,
            }),
        )
        .await;
        answer
            .send(Ok(CallRecordingResumed {
                call_id: self.call.id,
                resumed_at: part.started_at,
            }))
            .ok();

        if let Err(error) = self.start_media(&part, newly_resumed).await {
            span.record("outcome", "media_not_started");
            tracing::error!(error=?error, "failed to start a resumed recording's media");
            self.roll_back_resume(None).await;
            return;
        }
        span.record(
            "outcome",
            if newly_resumed {
                "resumed"
            } else {
                "already_recording"
            },
        );
    }

    /// Start the part's recorder and transcription agent, together.
    async fn start_media(
        &self,
        part: &RecordingPartStarted,
        newly_resumed: bool,
    ) -> Result<(), CallError> {
        // A part with a recorder started its media on an earlier ask.
        let media_started = part.egress_id.is_some();
        let egress = async {
            if media_started {
                return Ok("kept");
            }
            start_part_recorder(
                &self.repo,
                self.rtc.as_ref(),
                &self.call,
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
                self.rtc.stop_transcription(&self.call.room_name).await?;
            }
            self.rtc
                .dispatch_transcription_agent(&self.call.room_name)
                .await
                .map(|()| "dispatched")
        };
        let (egress, transcription) = tokio::join!(egress, transcription);
        let span = tracing::Span::current();
        span.record(
            "recording.egress",
            egress.as_ref().map_or("failed", |outcome| *outcome),
        );
        span.record(
            "recording.transcription",
            transcription.as_ref().map_or("failed", |outcome| *outcome),
        );
        egress
            .context("failed to start the call's recorder")
            .map_err(CallError::Internal)?;
        transcription
            .context("failed to start the call's transcription")
            .map_err(CallError::Internal)?;
        Ok(())
    }

    /// Put a call whose resume failed back to stopped with the stop's own
    /// steps: the part just opened closes, the room and everyone in it are
    /// told, the owner that the resume failed, and whatever of its media
    /// started is stopped. A resume the room never heard of answers the
    /// owner's `answer` with its failure once that is announced. Its own
    /// span, so the resume's fields keep what the resume did.
    async fn roll_back_resume(&self, answer: Option<Answer<CallRecordingResumed>>) {
        let span = tracing::info_span!(
            "call.recording.resume.roll_back",
            call.id = %self.call.id,
            outcome = tracing::field::Empty,
            recording.announced = tracing::field::Empty,
            recording.egress = tracing::field::Empty,
            recording.transcription = tracing::field::Empty,
            recording.media_attempts = tracing::field::Empty,
        );
        async {
            let failure = || {
                Err(CallError::Internal(anyhow::anyhow!(
                    "failed to tell the call's room its recording resumed"
                )))
            };
            let stopped = match self.store_stop().await {
                Ok(stopped) => stopped,
                Err(error) => {
                    tracing::Span::current().record("outcome", "not_stored");
                    tracing::error!(error=?error, "failed to put a call whose resume failed back to stopped");
                    if let Some(answer) = answer {
                        answer.send(failure()).ok();
                    }
                    return;
                }
            };
            self.announce_stopped(stopped.stopped_at, true).await;
            if let Some(answer) = answer {
                answer.send(failure()).ok();
            }
            let stopped_media = self.stop_media(stopped.egress_id.as_deref()).await;
            tracing::Span::current().record(
                "outcome",
                if stopped_media {
                    "stopped"
                } else {
                    "media_not_stopped"
                },
            );
        }
        .instrument(span)
        .await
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
        // A resumed meeting's session opens its own part as it starts; any
        // part started later is an owner's resume, which dispatched its agent.
        Ok(Some(recording)) => {
            recording.is_recording()
                && recording
                    .periods
                    .iter()
                    .filter(|period| period.started_at >= call.created_at)
                    .all(|period| period.started_at == call.created_at)
        }
        Ok(None) => false,
        Err(error) => {
            tracing::error!(error=?error, "failed to read whether the call's recording stopped");
            false
        }
    }
}
