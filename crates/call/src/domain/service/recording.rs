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
use opentelemetry::KeyValue;
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tracing::Instrument;

/// The stops, resumes and discards of live calls' recordings still running on their
/// own tasks after answering the owner. A graceful shutdown waits for them
/// ([`CallServiceImpl::finish_recording_changes`]), so a resume answered OK
/// never leaves a call saying it records with no recorder, and a stop never
/// leaves its recorder writing.
#[derive(Clone, Default)]
pub(super) struct RecordingChanges {
    pub(super) tasks: TaskTracker,
    /// Cancelled at shutdown: ends the slow retries of a recorder that would
    /// not stop ([`RecordingChange::keep_stopping_runaway_recorder`]).
    pub(super) shutdown: CancellationToken,
}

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
    /// Wait for the stops and resumes of recordings still running, after the
    /// server stopped taking requests. Each finishes its media steps and lets
    /// go of its call's recording; only the slow retries of a recorder that
    /// would not stop are cut short, and say so.
    pub async fn finish_recording_changes(&self) {
        self.recording_changes.shutdown.cancel();
        self.recording_changes.tasks.close();
        self.recording_changes.tasks.wait().await;
    }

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

    /// Hold the call's recording for a stop, resume or discard, so two never
    /// interleave: a stop listing the transcription agents could take out
    /// the one a resume just dispatched, and the later announcement must be
    /// the one that holds. While another change holds it, wait for it to let
    /// go ([`RECORDING_HOLD_WAIT`]): an owner who resumed by mistake and stops
    /// at once waits out the resume's recorder start instead of a refusal.
    /// One still held after that gets 409.
    async fn hold_recording(
        &self,
        call: Call,
        span: &tracing::Span,
    ) -> Result<RecordingChange<R, C, Cn>, CallError> {
        let deadline = tokio::time::Instant::now() + RECORDING_HOLD_WAIT;
        let mut attempts: u32 = 0;
        let until = loop {
            attempts += 1;
            let claimed = self
                .repo
                .claim_recording_change(&call.id)
                .await
                .map_err(|e| CallError::Internal(e.into()))?;
            if let Some(until) = claimed {
                span.record("recording.hold_attempts", attempts);
                break until;
            }

            if tokio::time::Instant::now() + RECORDING_HOLD_RETRY > deadline {
                span.record("recording.hold_attempts", attempts);
                span.record("outcome", "changing");
                return Err(CallError::Conflict(
                    "The call's recording is being stopped or resumed. Try again in a moment."
                        .to_string(),
                ));
            }
            tokio::time::sleep(RECORDING_HOLD_RETRY).await;
        };
        Ok(RecordingChange {
            changes: self.recording_changes.clone(),
            runaway_recorder: Mutex::new(None),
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
        fields(
            call.id = %call_id,
            outcome = tracing::field::Empty,
            recording.hold_attempts = tracing::field::Empty,
        )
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
        fields(
            call.id = %call_id,
            outcome = tracing::field::Empty,
            recording.hold_attempts = tracing::field::Empty,
        )
    )]
    pub(super) async fn discard_recording(
        &self,
        actor: MacroUserIdStr<'_>,
        call_id: Uuid,
    ) -> Result<CallRecordingDiscarded, CallError> {
        let span = tracing::Span::current();
        let (call, _) = self
            .owned_recorded_call(actor.clone(), call_id, &span)
            .await?;
        let change = self.hold_recording(call, &span).await?;
        let storage = self.recording_storage.clone();
        let events = self.event_broker.clone();
        let actor = actor.into_owned();
        let change_span = tracing::info_span!(
            "call.recording.discard",
            call.id = %call_id,
            outcome = tracing::field::Empty,
            recording.discarded_by = tracing::field::Empty,
            recording.parts = tracing::field::Empty,
            recording.transcript_segments = tracing::field::Empty,
            recording.voices = tracing::field::Empty,
            recording.announced = tracing::field::Empty,
            recording.egress = tracing::field::Empty,
            recording.transcription = tracing::field::Empty,
            recording.media_attempts = tracing::field::Empty,
            recording.files = tracing::field::Empty,
            recording.files_failed = tracing::field::Empty,
        );
        change
            .run(change_span, move |change, answer| async move {
                change
                    .discard(storage.as_ref(), &events, actor, answer)
                    .await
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
        fields(
            call.id = %call_id,
            outcome = tracing::field::Empty,
            recording.hold_attempts = tracing::field::Empty,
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

/// How long a stop or resume waits for another to let go of the call's
/// recording before it answers 409: longer than a resume's recorder takes to
/// start, or a stop's media take to stop.
const RECORDING_HOLD_WAIT: Duration = Duration::from_secs(10);

/// How often a stop or resume waiting for the call's recording asks again.
const RECORDING_HOLD_RETRY: Duration = Duration::from_millis(250);

/// The pauses between the further attempts to stop a recorder that would not
/// stop within [`MEDIA_STOP_RETRY_PAUSES`], once the hold on the call's
/// recording was let go: about four more minutes. A recorder still running
/// goes on writing what is said into the stopped part's file.
const RUNAWAY_RECORDER_RETRY_PAUSES: [Duration; 6] = [
    Duration::from_secs(10),
    Duration::from_secs(20),
    Duration::from_secs(30),
    Duration::from_secs(60),
    Duration::from_secs(60),
    Duration::from_secs(60),
];

/// Counts recorders that would not stop with their recording, by how it
/// ended: `stopped` later, `gave_up`, or `shutdown`.
const RUNAWAY_RECORDERS_METRIC: &str = "call.recording.runaway_recorders";

/// A stop or resume of a live call's recording that holds its recording.
/// It runs on a task of its own, which answers the owner as soon as the
/// change is stored and everyone was told, and goes on with the recorder
/// and the transcription agent, which take from a fraction of a second to
/// stop up to seconds to start, before it lets go of the recording. An
/// owner who stops waiting never leaves a change half done.
struct RecordingChange<R, C, Cn> {
    changes: RecordingChanges,
    /// A recorder that would not stop within the hold, which the change
    /// keeps trying to stop after it lets go.
    runaway_recorder: Mutex<Option<String>>,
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
    /// the call's recording when the change is done, then goes on stopping a
    /// recorder that would not stop, and a graceful shutdown waits for it.
    async fn run<T, F, Fut>(self, span: tracing::Span, change: F) -> Result<T, CallError>
    where
        T: Send + 'static,
        F: FnOnce(Arc<Self>, Answer<T>) -> Fut,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let held = Arc::new(self);
        let (answer, answered) = oneshot::channel();
        let work = change(held.clone(), answer);
        let tasks = held.changes.tasks.clone();
        tasks.spawn(
            async move {
                work.await;
                held.release().await;
                held.keep_stopping_runaway_recorder().await;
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
        if let Some(egress_id) = egress_id.filter(|_| !egress_stopped) {
            *self
                .runaway_recorder
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(egress_id.to_string());
        }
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

    /// Store the discard with its stop and who asked, then tell everyone it
    /// was discarded while the recorder and the transcription agent stop: the
    /// owner hears back once everyone was told, and is never told a plain
    /// stop first. A first discard is published on the calls topic with who
    /// discarded it, as a record's delete is. Only then are the stored files
    /// deleted; one that fails stays pending on its part for the call
    /// sweeper, so nothing discarded is kept.
    async fn discard<S: RecordingStorage, B: MacroEventBroker>(
        &self,
        storage: &S,
        events: &B,
        actor: MacroUserIdStr<'static>,
        answer: Answer<CallRecordingDiscarded>,
    ) {
        let span = tracing::Span::current();
        let discarded = match self.store_discard(actor.as_ref()).await {
            Ok(discarded) => discarded,
            Err(error) => {
                span.record("outcome", "not_stored");
                answer.send(Err(error)).ok();
                return;
            }
        };
        // An opaque id: a Macro user id is an email address.
        if let Some(id) = discarded.discarded_by_macro_user_id {
            span.record("recording.discarded_by", tracing::field::display(id));
        }
        span.record("recording.parts", discarded.parts);
        span.record(
            "recording.transcript_segments",
            discarded.transcript_segments,
        );
        span.record("recording.voices", discarded.voices);

        let call_id = self.call.id;
        let discarded_at = discarded.discarded_at;
        let discarded_by = discarded.discarded_by.clone();
        if discarded.newly_discarded {
            publish_call_event(
                events,
                &CallMacroEvent::recording_discarded(CallRecordingDiscardedMetadata {
                    call_id,
                    channel_id: self.call.channel_id,
                    actor_user_id: actor,
                    discarded_at,
                }),
            );
        }
        let announced = async {
            self.announce_discarded(discarded_at, &discarded_by).await;
            answer
                .send(Ok(CallRecordingDiscarded {
                    call_id,
                    discarded_at,
                    discarded_by: discarded_by.clone(),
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

    async fn store_discard(&self, actor: &str) -> Result<DiscardedCallRecording, CallError> {
        self.repo
            .discard_recording(&self.call.id, actor)
            .await
            .map_err(|e| CallError::Internal(e.into()))?
            .ok_or_else(|| CallError::NotFound("call".to_string()))
    }

    /// Tell the room and the Macro participants' own connections that the
    /// recording stopped and everything recorded so far was deleted, and by
    /// whom. A failure to tell is logged: the discard is stored either way.
    async fn announce_discarded(&self, discarded_at: DateTime<Utc>, discarded_by: &str) {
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
            "discarded_by": discarded_by,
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

    /// Keep trying to stop a recorder that would not stop within the hold,
    /// with longer pauses ([`RUNAWAY_RECORDER_RETRY_PAUSES`]), after the
    /// change let go of the call's recording so the owner may change it
    /// again meanwhile. A shutdown cuts it short. How it ends is counted
    /// ([`RUNAWAY_RECORDERS_METRIC`]), and a recorder never stopped is an
    /// error: its part's file holds what was said after the stop.
    async fn keep_stopping_runaway_recorder(&self) {
        let runaway = self
            .runaway_recorder
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        let Some(egress_id) = runaway else {
            return;
        };
        let span = tracing::info_span!(
            "call.recording.stop_runaway_recorder",
            call.id = %self.call.id,
            outcome = tracing::field::Empty,
            recording.media_attempts = tracing::field::Empty,
        );
        async {
            let mut attempts: u8 = 0;
            let retries = async {
                for pause in RUNAWAY_RECORDER_RETRY_PAUSES {
                    tokio::time::sleep(pause).await;
                    attempts += 1;
                    let stopped = self
                        .rtc
                        .stop_egress(&egress_id)
                        .await
                        .inspect_err(|error| tracing::warn!(error=?error, attempts, "failed to stop the call's runaway recorder"))
                        .is_ok();
                    if stopped {
                        return true;
                    }
                }
                false
            };
            let outcome = match self.changes.shutdown.run_until_cancelled(retries).await {
                Some(true) => "stopped",
                Some(false) => "gave_up",
                None => "shutdown",
            };
            let span = tracing::Span::current();
            span.record("outcome", outcome);
            span.record("recording.media_attempts", attempts);
            if outcome != "stopped" {
                tracing::error!(
                    attempts,
                    outcome,
                    "the call's recorder kept running after its recording stopped: its part's file holds what was said after the stop"
                );
            }
            opentelemetry::global::meter("call")
                .u64_counter(RUNAWAY_RECORDERS_METRIC)
                .build()
                .add(1, &[KeyValue::new("outcome", outcome)]);
        }
        .instrument(span)
        .await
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

/// Delete the file a recorder stored after its stretch was discarded. One
/// that fails stays pending on its part, and the call sweeper deletes it.
pub(super) async fn delete_late_discarded_file<R: CallRepository, S: RecordingStorage>(
    repo: &R,
    storage: &S,
    egress_id: &str,
    discarded: &DiscardedPartFiles,
) {
    let files = delete_discarded_files(repo, storage, std::slice::from_ref(discarded)).await;
    tracing::info!(
        egress_id,
        files_deleted = files.deleted,
        files_failed = files.failed,
        "deleted the file of a discarded recording"
    );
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
