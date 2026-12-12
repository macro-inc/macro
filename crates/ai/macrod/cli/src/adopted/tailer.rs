//! Background JSONL transcript tailing, history replay, lazy transcript
//! discovery, and liveness checks for [`AdoptedSessionManager`].
//!
//! Zero harness-specific branches: every transcript fold, tool-tracking rule,
//! and discovery search plan delegates to [`macrod_core::adapter::adapter_for`].

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Instant, SystemTime};

use agent_client_protocol::Error;
use agent_client_protocol::schema::v1::StopReason;
use agent_fold_core::transcript::LogEvent;
use agent_runtime_protocol_core::turn::TurnOutcome;
use macrod_core::adapter::{OpenTool, adapter_for};
use macrod_core::adopted::AdoptedRecord;
use macrod_core::domain::{NativeSessionId, TranscriptTurn, TurnPollingPolicy, finished_as};
use macrod_core::permission::apply_tool_track_action;
use macrod_core::ports::AdoptedStorePort as _;
use tokio_util::sync::CancellationToken;

use super::{AdoptedSession, AdoptedSessionManager, LiveState, internal_error, lock};
use crate::native_bridge::steer::{self, SteeringError};
use crate::native_bridge::transcript_fs::locate_transcript;

impl AdoptedSessionManager {
    pub(super) fn spawn_tailer(self: &Arc<Self>, session: &Arc<AdoptedSession>) {
        let tailer_cancel = self.shutdown.child_token();
        if let Some(previous) = lock(&session.tailer_cancel).replace(tailer_cancel.clone()) {
            previous.cancel();
        }
        let manager = Arc::downgrade(self);
        let session = Arc::downgrade(session);
        let policy = TurnPollingPolicy::DEFAULT;
        tokio::spawn(async move {
            let mut ticks = 0u32;
            let mut open = false;
            let mut settled = 0u32;
            let mut last_output = Instant::now();
            loop {
                tokio::select! {
                    () = tailer_cancel.cancelled() => break,
                    () = tokio::time::sleep(policy.poll_interval) => {}
                }
                let (Some(manager), Some(session)) = (manager.upgrade(), session.upgrade()) else {
                    break;
                };
                if session.prompt_pending.load(Ordering::SeqCst) {
                    continue;
                }
                let Ok(mut guard) = session.live.try_lock() else {
                    continue;
                };
                let Some(live) = guard.as_mut() else {
                    continue;
                };
                ticks = ticks.wrapping_add(1);
                match manager.forward(&session, live, &mut None) {
                    Ok((moved, ended)) => {
                        if moved {
                            last_output = Instant::now();
                            settled = 0;
                        }
                        open =
                            ended.is_none() && live.turn == TranscriptTurn::Open && (open || moved);
                    }
                    Err(error) => {
                        tracing::warn!(
                            adopted_session_id = %session.id,
                            error = %error.message,
                            "adopted transcript observation stopped"
                        );
                        manager.turn_complete(
                            session.id,
                            TurnOutcome::Failed {
                                message: "native transcript could not be read; reload the session"
                                    .to_owned(),
                            },
                        );
                        break;
                    }
                }
                let record = lock(&session.record).clone();
                if record.steering.is_bidirectional()
                    && ticks.is_multiple_of(policy.status_every.get())
                    && open
                {
                    let polled = tokio::select! {
                        () = tailer_cancel.cancelled() => break,
                        res = tokio::time::timeout(
                            policy.closed_check_timeout,
                            steer::info(&record.steering),
                        ) => res,
                    };
                    let idle = matches!(polled, Ok(Ok(info)) if info.status.is_idle());
                    settled = if idle { settled + 1 } else { 0 };
                    if settled >= policy.settled_checks.get()
                        && last_output.elapsed() >= policy.settled_quiet
                    {
                        tracing::info!(
                            adopted_session_id = %session.id,
                            "adopted native turn settled without a transcript ending"
                        );
                        manager.turn_complete(session.id, TurnOutcome::Finished);
                        live.turn = TranscriptTurn::Ended;
                        open = false;
                        settled = 0;
                    }
                }
                if record.steering.is_bidirectional()
                    && ticks.is_multiple_of(policy.closed_check_every.get())
                    && manager
                        .check_if_closed(&record, &session, live, &tailer_cancel)
                        .await
                {
                    break;
                }
            }
        });
    }

    async fn check_if_closed(
        &self,
        record: &AdoptedRecord,
        session: &AdoptedSession,
        live: &mut LiveState,
        cancel: &CancellationToken,
    ) -> bool {
        if live.closed_reported {
            return true;
        }
        let polled = tokio::select! {
            () = cancel.cancelled() => return true,
            res = tokio::time::timeout(
                TurnPollingPolicy::DEFAULT.closed_check_timeout,
                steer::info(&record.steering),
            ) => res,
        };
        let error = match polled {
            Ok(Ok(_)) => {
                live.seen_alive = true;
                return false;
            }
            Ok(Err(error)) => error,
            Err(_) => return false,
        };
        if !live.seen_alive || !error.missing_target() {
            return false;
        }
        tracing::info!(adopted_session_id = %session.id, "adopted native terminal closed");
        self.report_closed(session, live);
        true
    }

    pub(super) fn forward(
        &self,
        session: &AdoptedSession,
        live: &mut LiveState,
        open_tool: &mut Option<OpenTool>,
    ) -> Result<(bool, Option<StopReason>), Error> {
        let mut moved = false;
        let mut ended = None;
        if live.pending.is_empty() {
            live.pending = self.drain(session, live)?.into();
        }
        let adapter = adapter_for(lock(&session.record).harness_kind);
        while let Some(event) = live.pending.pop_front() {
            match event {
                LogEvent::ModelChanged(_) => {}
                LogEvent::Update(update) => {
                    moved = true;
                    live.turn = TranscriptTurn::Open;
                    apply_tool_track_action(adapter, open_tool, &update);
                    self.notify_update(session.id, update);
                }
                LogEvent::TurnEnded(stop) => {
                    live.turn = TranscriptTurn::Ended;
                    self.turn_complete(session.id, finished_as(stop));
                    ended = Some(stop);
                    break;
                }
                LogEvent::LateUpdate(update) => {
                    moved = true;
                    self.notify_update(session.id, update);
                    if !session.prompt_pending.load(Ordering::SeqCst) {
                        self.turn_complete(session.id, TurnOutcome::Finished);
                    }
                }
            }
        }
        Ok((moved, ended))
    }

    pub(super) fn catch_up(
        &self,
        session: &AdoptedSession,
        live: &mut LiveState,
    ) -> Result<(), Error> {
        loop {
            let offset = live.cursor.offset();
            self.forward(session, live, &mut None)?;
            if offset == live.cursor.offset() && live.pending.is_empty() {
                return Ok(());
            }
        }
    }

    fn drain(
        &self,
        session: &AdoptedSession,
        live: &mut LiveState,
    ) -> Result<Vec<LogEvent>, Error> {
        if live.path.is_none() {
            let record = lock(&session.record).clone();
            if let Some(found) = self.locate_for_record(&record, live.started) {
                live.path = Some(found.clone());
                let mut rec = lock(&session.record);
                if rec.transcript_path.is_none() {
                    rec.transcript_path = Some(found);
                    let _ = self.store.save(&rec);
                }
            }
        }
        let Some(path) = &live.path else {
            return Ok(Vec::new());
        };
        let lines = live.cursor.read(path).map_err(|error| {
            internal_error(format!("could not read native transcript: {error}"))
        })?;
        Ok(lines
            .into_iter()
            .flat_map(|line| live.fold.feed_line(&line))
            .collect())
    }

    pub(super) fn locate_for_record(
        &self,
        record: &AdoptedRecord,
        started: SystemTime,
    ) -> Option<PathBuf> {
        self.locate_with_hint(record, started, record.native_session_id.as_ref())
    }

    pub(super) fn locate_with_hint(
        &self,
        record: &AdoptedRecord,
        started: SystemTime,
        native_id: Option<&NativeSessionId>,
    ) -> Option<PathBuf> {
        let home = self.home.as_deref()?;
        let mut claimed = lock(&self.claimed);
        let path = locate_transcript(
            record.harness_kind,
            home,
            &record.cwd,
            native_id,
            started,
            &claimed,
        )?;
        claimed.insert(path.clone());
        Some(path)
    }
}

/// Check whether a stored adopted record is still live, bounding every
/// Herdr `info()` probe with [`TurnPollingPolicy::DEFAULT.closed_check_timeout`]
/// so a wedged target never stalls `session/list`.
pub(super) async fn is_record_live(record: &AdoptedRecord) -> bool {
    let policy = TurnPollingPolicy::DEFAULT;
    if record.steering.is_bidirectional() {
        for _ in 0..policy.live_session_lookups.get() {
            match tokio::time::timeout(policy.closed_check_timeout, steer::info(&record.steering))
                .await
            {
                Ok(Ok(_)) => return true,
                Ok(Err(error)) if error.missing_target() => return false,
                Ok(Err(SteeringError::ObserveOnly)) => return true,
                Ok(Err(error)) => {
                    tracing::warn!(
                        adopted_session_id = %record.acp_session_id,
                        %error,
                        "could not tell whether an adopted terminal still runs"
                    );
                }
                Err(_) => {
                    tracing::warn!(
                        adopted_session_id = %record.acp_session_id,
                        "timed out probing adopted terminal liveness"
                    );
                    return false;
                }
            }
        }
        return false;
    }
    match &record.transcript_path {
        Some(path) => path.is_file(),
        None => true,
    }
}
