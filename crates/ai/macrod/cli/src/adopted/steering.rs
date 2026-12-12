//! Bidirectional prompt steering, turn following, Esc cancellation, and
//! permission-dialog forwarding for [`AdoptedSessionManager`].
//!
//! Zero harness-specific branches: dialog classification, exit confirmations,
//! and permission planning delegate to [`macrod_core::adapter::adapter_for`].

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

use agent_client_protocol::Error;
use agent_client_protocol::schema::v1::{PromptRequest, StopReason};
use agent_runtime_protocol_core::turn::{FailureNotice, FailureNoticeKind};
use macrod_core::adapter::{DialogRecognition, OpenTool, adapter_for};
use macrod_core::adopted::AdoptedRecord;
use macrod_core::domain::{
    AdoptedSessionId, AgentStatus, DialogGeneration, DialogIdentity, LogicalKey, TranscriptTurn,
    TurnPollingPolicy,
};
use macrod_core::permission::{ALLOW, PermissionPlan, selected_option};
use macrod_core::ports::AdoptedStorePort as _;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::{
    AdoptedSession, AdoptedSessionManager, LiveState, internal_error, invalid_params, lock,
};
use crate::acp_line;
use crate::native_bridge::steer;
use crate::native_bridge::tail::Cursor;

struct PromptPending<'a>(&'a AtomicBool);
impl Drop for PromptPending<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

struct PromptCancellation<'a>(&'a Mutex<Option<CancellationToken>>);
impl Drop for PromptCancellation<'_> {
    fn drop(&mut self) {
        lock(self.0).take();
    }
}

struct PermissionEpoch(Arc<AtomicU64>);
impl Drop for PermissionEpoch {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// Cancels any in-flight `session/request_permission` call when a dialog is
/// dismissed locally, replaced by another dialog, or when `follow` exits.
#[derive(Default)]
struct DialogCancellation(Option<CancellationToken>);

impl DialogCancellation {
    fn cancel_current(&mut self) {
        if let Some(token) = self.0.take() {
            token.cancel();
        }
    }

    fn start_new(&mut self) -> CancellationToken {
        self.cancel_current();
        let token = CancellationToken::new();
        self.0 = Some(token.clone());
        token
    }
}

impl Drop for DialogCancellation {
    fn drop(&mut self) {
        self.cancel_current();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Interrupted {
    Ended(StopReason),
    Stopped,
    Running,
}

fn not_delivered() -> Error {
    let notice = FailureNotice {
        kind: FailureNoticeKind::PromptNotDelivered,
        title: "Message not delivered".to_owned(),
        body: "The turn running in the local terminal was stopped before this message was typed in, so the agent never received it. Send it again.".to_owned(),
        link: None,
    };
    internal_error("the prompt was stopped before it reached the native agent")
        .data(serde_json::to_value(notice).ok())
}

fn turn_running(status: AgentStatus, live: &LiveState) -> bool {
    status == AgentStatus::Working && live.turn == TranscriptTurn::Open
}

impl AdoptedSessionManager {
    /// `session/prompt`: steer a bidirectional target (Herdr Core / Legacy)
    /// and stream the turn + permission dialogs, or answer observe-only
    /// sessions with a crisp notice.
    pub(crate) async fn prompt(self: &Arc<Self>, request: PromptRequest) -> Result<Value, Error> {
        let id = AdoptedSessionId::parse(&request.session_id.0).map_err(|_| {
            invalid_params(format!("invalid adopted session id {}", request.session_id))
        })?;
        let session = self.require_session(id)?;
        if session.prompt_pending.swap(true, Ordering::SeqCst) {
            return Err(invalid_params("a prompt is already in progress"));
        }
        let _pending = PromptPending(&session.prompt_pending);

        let record = lock(&session.record).clone();
        let adapter = adapter_for(record.harness_kind);
        if !record.steering.is_bidirectional() {
            let notice = format!(
                "This {} session is attached in observe-only mode (live transcript streaming is active, but remote prompting is unavailable for this terminal). Continue typing directly in the local terminal, or run the agent inside Herdr for full bidirectional remote control.",
                adapter.display_name(),
            );
            self.notify_update(
                session.id,
                json!({
                    "sessionUpdate": "agent_message_chunk",
                    "content": {"type": "text", "text": notice},
                }),
            );
            return Ok(json!({"stopReason": StopReason::EndTurn}));
        }

        let started_turn = Instant::now();
        let text = acp_line::prompt_text(&request.prompt);
        let cancel = CancellationToken::new();
        *lock(&session.cancel) = Some(cancel.clone());
        let _cancellation = PromptCancellation(&session.cancel);

        let mut guard = session.live.lock().await;
        if guard.is_none() {
            let started = UNIX_EPOCH + Duration::from_secs(record.started_at);
            let path = record
                .transcript_path
                .clone()
                .or_else(|| self.locate_for_record(&record, started));
            let mut live = LiveState {
                started,
                fold: adapter.new_transcript_fold(),
                path,
                cursor: Cursor::default(),
                pending: VecDeque::new(),
                turn: TranscriptTurn::default(),
                seen_alive: true,
                closed_reported: false,
            };
            self.catch_up(&session, &mut live)?;
            *guard = Some(live);
        }
        let live = guard.as_mut().expect("live state initialized above");

        // Wait for any already-running native turn to finish before typing.
        loop {
            if cancel.is_cancelled() {
                return Err(not_delivered());
            }
            let info = steer::info(&record.steering).await;
            self.catch_up(&session, live)?;
            if !info.as_ref().is_ok_and(|info| {
                info.status == AgentStatus::Blocked || turn_running(info.status, live)
            }) {
                match info {
                    Ok(_) => break,
                    Err(error) if error.missing_target() => {
                        self.report_closed(&session, live);
                        return Err(internal_error(format!(
                            "the adopted session's terminal is gone: {error}"
                        )));
                    }
                    Err(error) => return Err(internal_error(error.to_string())),
                }
            }
            if info
                .as_ref()
                .is_ok_and(|info| info.status == AgentStatus::Blocked)
                && self.stay(&record).await?
            {
                continue;
            }
            self.follow(&record, &session, live, &cancel, true).await?;
            if cancel.is_cancelled() {
                return Err(not_delivered());
            }
        }

        self.catch_up(&session, live)?;
        if cancel.is_cancelled() {
            return Err(not_delivered());
        }
        steer::send_prompt(&record.steering, &text)
            .await
            .map_err(|error| internal_error(error.to_string()))?;

        let stop = self.follow(&record, &session, live, &cancel, false).await?;
        *lock(&session.cancel) = None;
        tracing::info!(
            adopted_session_id = %session.id,
            harness_kind = %record.harness_kind,
            turn_ms = started_turn.elapsed().as_millis() as u64,
            "adopted prompt turn completed"
        );
        Ok(json!({"stopReason": stop}))
    }

    /// `session/cancel`: cancel an in-flight Macro prompt or interrupt a live
    /// turn running in Herdr.
    pub(crate) fn cancel(self: &Arc<Self>, session_id: AdoptedSessionId) {
        let Ok(session) = self.require_session(session_id) else {
            return;
        };
        if let Some(cancel) = lock(&session.cancel).as_ref() {
            cancel.cancel();
            return;
        }
        let record = lock(&session.record).clone();
        if !record.steering.is_bidirectional() {
            return;
        }
        let manager = Arc::clone(self);
        tokio::spawn(async move {
            let mut guard = session.live.lock().await;
            let Some(live) = guard.as_mut() else {
                return;
            };
            let Ok(info) = steer::info(&record.steering).await else {
                return;
            };
            if info.status != AgentStatus::Blocked && !turn_running(info.status, live) {
                return;
            }
            if let Err(error) = steer::interrupt(&record.steering).await {
                tracing::warn!(
                    adopted_session_id = %session.id,
                    %error,
                    "could not interrupt adopted session"
                );
                let _ = manager
                    .interrupt_with_esc(&record, &session, live, &mut None)
                    .await;
            }
        });
    }

    async fn stay(&self, record: &AdoptedRecord) -> Result<bool, Error> {
        let adapter = adapter_for(record.harness_kind);
        let before = steer::info(&record.steering)
            .await
            .map_err(|error| internal_error(error.to_string()))?;
        let screen = steer::read_screen(&record.steering)
            .await
            .map_err(|error| internal_error(error.to_string()))?;
        let DialogRecognition::ExitConfirmation { dismiss_key } =
            adapter.classify_dialog(&screen, None)
        else {
            return Ok(false);
        };
        let identity = DialogIdentity::new(before.state_change_seq, screen);
        let after = steer::info(&record.steering)
            .await
            .map_err(|error| internal_error(error.to_string()))?;
        let current = steer::read_screen(&record.steering)
            .await
            .map_err(|error| internal_error(error.to_string()))?;
        if !identity.matches(after.state_change_seq, &current, after.status) {
            return Ok(false);
        }
        steer::send_keys(&record.steering, &[dismiss_key])
            .await
            .map_err(|error| internal_error(error.to_string()))?;
        tokio::time::sleep(TurnPollingPolicy::DEFAULT.poll_interval).await;
        Ok(true)
    }

    async fn follow(
        self: &Arc<Self>,
        record: &AdoptedRecord,
        session: &Arc<AdoptedSession>,
        live: &mut LiveState,
        cancel: &CancellationToken,
        running: bool,
    ) -> Result<StopReason, Error> {
        let policy = TurnPollingPolicy::DEFAULT;
        let started = Instant::now();
        let mut ticks = 0u32;
        let mut settled = 0u32;
        let mut missing = 0u32;
        let mut active = running;
        let mut open_tool: Option<OpenTool> = None;
        let generation = Arc::new(AtomicU64::new(0));
        let mut asking = false;
        let mut dialog_cancel = DialogCancellation::default();
        let mut last_output = Instant::now();
        let mut asked_seq = None;
        let mut interrupt_failed = false;
        let _epoch = PermissionEpoch(Arc::clone(&generation));

        loop {
            tokio::select! {
                () = cancel.cancelled(), if !interrupt_failed => {
                    dialog_cancel.cancel_current();
                    match self.interrupt_with_esc(record, session, live, &mut open_tool).await? {
                        Interrupted::Ended(stop) => return Ok(stop),
                        Interrupted::Stopped => {
                            self.forward(session, live, &mut open_tool)?;
                            live.turn = TranscriptTurn::Ended;
                            return Ok(StopReason::Cancelled);
                        }
                        Interrupted::Running => {}
                    }
                    tracing::warn!(
                        adopted_session_id = %session.id,
                        "adopted native turn kept running after Esc"
                    );
                    interrupt_failed = true;
                }
                () = tokio::time::sleep(policy.poll_interval) => {}
            }

            let (moved, ended) = self.forward(session, live, &mut open_tool)?;
            if moved {
                last_output = Instant::now();
            }
            if let Some(stop) = ended {
                return Ok(stop);
            }

            ticks += 1;
            if !ticks.is_multiple_of(policy.status_every.get()) {
                continue;
            }
            let info = match steer::info(&record.steering).await {
                Ok(info) => {
                    missing = 0;
                    live.seen_alive = true;
                    if live.path.is_none() {
                        let hint = info.native_session_id();
                        live.path = self.locate_with_hint(record, live.started, hint.as_ref());
                        if let Some(ref found) = live.path {
                            let mut rec = lock(&session.record);
                            rec.transcript_path = Some(found.clone());
                            let _ = self.store.save(&rec);
                        }
                    }
                    info
                }
                Err(error) => {
                    missing += 1;
                    if missing >= policy.missing_target_checks.get() {
                        return Err(internal_error(format!(
                            "the adopted session's terminal is gone: {error}"
                        )));
                    }
                    continue;
                }
            };

            let status = info.status;
            if asked_seq.is_some_and(|seq| seq != info.state_change_seq) {
                asking = false;
                dialog_cancel.cancel_current();
                generation.fetch_add(1, Ordering::SeqCst);
            }
            if status != AgentStatus::Blocked && std::mem::take(&mut asking) {
                dialog_cancel.cancel_current();
                generation.fetch_add(1, Ordering::SeqCst);
            }
            match status {
                AgentStatus::Blocked => {
                    settled = 0;
                    if !std::mem::replace(&mut asking, true) {
                        asked_seq = Some(info.state_change_seq);
                        let current =
                            DialogGeneration::new(generation.fetch_add(1, Ordering::SeqCst) + 1);
                        let token = dialog_cancel.start_new();
                        self.ask_permission(
                            record.clone(),
                            session,
                            open_tool.clone(),
                            current,
                            &generation,
                            token,
                        );
                    }
                }
                AgentStatus::Working => {
                    active = true;
                    settled = 0;
                }
                AgentStatus::Idle | AgentStatus::Done => {
                    settled += 1;
                    if active
                        && settled >= policy.settled_checks.get()
                        && last_output.elapsed() >= policy.settled_quiet
                    {
                        self.forward(session, live, &mut open_tool)?;
                        live.turn = TranscriptTurn::Ended;
                        return Ok(StopReason::EndTurn);
                    }
                    if !active && started.elapsed() > policy.quiet_start {
                        return Err(internal_error(
                            "the native TUI did not confirm prompt submission; check its input in Herdr",
                        ));
                    }
                }
                AgentStatus::Unknown => {}
            }
        }
    }

    fn ask_permission(
        self: &Arc<Self>,
        record: AdoptedRecord,
        session: &Arc<AdoptedSession>,
        tool: Option<OpenTool>,
        generation: DialogGeneration,
        blocked: &Arc<AtomicU64>,
        dialog_cancel: CancellationToken,
    ) {
        let manager = Arc::clone(self);
        let session = Arc::clone(session);
        let blocked = Arc::clone(blocked);
        tokio::spawn(async move {
            manager
                .answer_permission(
                    &record,
                    &session,
                    tool,
                    generation,
                    &blocked,
                    &dialog_cancel,
                )
                .await;
        });
    }

    pub(super) async fn answer_permission(
        &self,
        record: &AdoptedRecord,
        session: &AdoptedSession,
        tool: Option<OpenTool>,
        generation: DialogGeneration,
        blocked: &AtomicU64,
        dialog_cancel: &CancellationToken,
    ) {
        let adapter = adapter_for(record.harness_kind);
        let Ok(before) = steer::info(&record.steering).await else {
            return;
        };
        // The dialog may have been answered in the terminal before this task
        // ran: only a still-blocked agent on this dialog gets a note or a
        // question, so a moved-on screen never reads as "needs input".
        if before.status != AgentStatus::Blocked
            || blocked.load(Ordering::SeqCst) != generation.value()
        {
            return;
        }
        let Ok(screen) = steer::read_screen(&record.steering).await else {
            return;
        };
        let DialogRecognition::Permission(dialog) = adapter.classify_dialog(&screen, tool.as_ref())
        else {
            self.notify_update(
                session.id,
                json!({
                    "sessionUpdate": "agent_message_chunk",
                    "content": {"type": "text", "text": "The native agent needs input in its local terminal."},
                }),
            );
            return;
        };
        let identity = DialogIdentity::new(before.state_change_seq, screen);
        let plan = PermissionPlan::build(
            &dialog,
            tool.as_ref(),
            format!("adopted-permission-{}", generation.value()),
        );
        let standing = plan
            .always
            .as_ref()
            .and_then(|always| always.standing_key())
            .is_some_and(|key| lock(&session.always_allowed).contains(key));
        let choice = if standing {
            tracing::info!(
                adopted_session_id = %session.id,
                harness_kind = %record.harness_kind,
                "adopted permission dialog approved by a standing approval"
            );
            Some(ALLOW.to_owned())
        } else {
            self.call(
                "session/request_permission",
                json!({
                    "sessionId": session.id.as_wire_string(),
                    "toolCall": {
                        "toolCallId": plan.tool_call_id,
                        "title": plan.title,
                        "status": "pending",
                    },
                    "options": plan.options_json(),
                }),
                dialog_cancel,
            )
            .await
            .and_then(Result::ok)
            .and_then(|answer| selected_option(&answer))
        };
        if blocked.load(Ordering::SeqCst) != generation.value() {
            return;
        }
        let Ok(after) = steer::info(&record.steering).await else {
            return;
        };
        let Ok(current_screen) = steer::read_screen(&record.steering).await else {
            return;
        };
        if !identity.matches(after.state_change_seq, &current_screen, after.status) {
            return;
        }
        let Some((key, remember)) = plan.resolve_choice(choice.as_deref()) else {
            return;
        };
        if blocked.load(Ordering::SeqCst) != generation.value() {
            return;
        }
        if let Err(error) = steer::send_keys(&record.steering, &[key]).await {
            tracing::warn!(%error, "could not answer adopted session permission dialog");
            return;
        }
        if let Some(tool) = remember {
            lock(&session.always_allowed).insert(tool);
        }
    }

    async fn interrupt_with_esc(
        &self,
        record: &AdoptedRecord,
        session: &AdoptedSession,
        live: &mut LiveState,
        open_tool: &mut Option<OpenTool>,
    ) -> Result<Interrupted, Error> {
        let policy = TurnPollingPolicy::DEFAULT;
        let mut presses = 0;
        loop {
            if let Some(stop) = self.forward(session, live, open_tool)?.1 {
                return Ok(Interrupted::Ended(stop));
            }
            if presses == policy.interrupt_presses.get() {
                return Ok(Interrupted::Running);
            }
            presses += 1;
            steer::send_keys(&record.steering, &[LogicalKey::Esc])
                .await
                .map_err(|error| internal_error(error.to_string()))?;
            for _ in 0..policy.interrupt_checks.get() {
                tokio::time::sleep(policy.poll_interval).await;
                let status = steer::info(&record.steering)
                    .await
                    .map_err(|error| internal_error(error.to_string()))?
                    .status;
                if let Some(stop) = self.forward(session, live, open_tool)?.1 {
                    return Ok(Interrupted::Ended(stop));
                }
                if status.is_idle() {
                    return Ok(Interrupted::Stopped);
                }
            }
        }
    }
}
