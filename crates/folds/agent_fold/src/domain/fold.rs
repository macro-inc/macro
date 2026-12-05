//! Collapsing a session's protocol log into renderable messages.
//!
//! # Why this cannot fail
//!
//! [`fold`] is total. Messages are derived on every read, so returning an
//! error would mean rendering an empty channel - strictly worse than rendering
//! a partially-understood session. Every case that looks like a failure is
//! instead a state worth showing:
//!
//! - A tool call with no result is in flight, or was interrupted when the
//!   session died. Its status stays [`ToolStatus::Pending`].
//! - A tool call whose opening frame carried no useful fields gets them from
//!   later patches. Until then it renders as a bare tool row.
//! - A permission request with no answer is outstanding.
//! - A question the agent asked with no answer is outstanding too - in the
//!   transcript forever, on the metadata only while its turn is open.
//!
//! What is left over - a patch for a tool call that was never opened, an
//! update variant this fold does not model - is logged through [`FoldError`]
//! at [`tracing::Level::WARN`] instead, rather than aborting or being
//! threaded through the return value. That keeps the render path lenient
//! while letting tests be strict: a replay test asserts that folding a
//! recording logs nothing, so protocol drift fails loudly locally (where the
//! recordings live) rather than silently degrading in production.
//!
//! # Why one match rather than a registry
//!
//! Dispatch is a single explicit `match` over the protocol, in [`State::step`]
//! and the handlers it calls. A registry of self-describing handlers would
//! move the decision of what matches what into data, where it is invisible;
//! here every frame this fold understands is named in one place you can read
//! top-to-bottom, and every frame it ignores is an explicit arm.
//!
//! # Why the machine, and not `Iterator::fold`
//!
//! [`FoldMachineImpl`] is the fold; [`fold`] is a loop over it. The batch
//! form used to be primary - `log.into_iter().fold(State::default(), step)` -
//! and that shape forced two things this crate can no longer afford. It could
//! only answer "what does this whole log derive", so `agent_session` refolded
//! every session from scratch on every appended frame; and it held a turn's
//! agent message aside until the turn closed, so there was nothing to show a
//! reader while the agent was still talking.
//!
//! So the state is now a struct you push frames into. A turn's agent message
//! is pushed into [`State::messages`] the moment the agent produces its first
//! part and mutated in place afterwards, and each push reports which message
//! it touched. Both callers read the same machine: [`fold`] drives it to the
//! end and takes the messages, while a live session watches the per-push
//! reports. Deriving both from one implementation is what keeps them
//! agreeing - and they must agree exactly, because a
//! [`MessageId`](crate::domain::model::MessageId) derived here is persisted
//! on a comms placeholder row.

use std::borrow::Cow;

use agent_client_protocol::schema::v1::SessionId;
use agent_runtime_protocol::domain::action::AgentActionId;

use crate::domain::log::{AgentSessionId, AgentSessionLog};
use crate::domain::model::{
    ElicitationRequestId, FoldEvent, FoldedMessage, SessionMetadata, TurnId,
};
use crate::domain::ports::{FoldMachine, FoldSession, LogRepo};

/// Config-option and session-info bookkeeping.
mod config;
/// Prose and reasoning chunks, and adding parts to the agent message.
mod content;
/// Control operations: set-model, compact, stop.
mod control;
/// ACP-to-vocabulary conversions shared by the handlers.
mod convert;
/// Questions the agent asks the user, their answers, and their completion.
mod elicitation;
/// Permission requests and their answers.
mod permission;
/// The agent's plan (todo list).
mod plan;
/// Transactional generic ACP history replacement.
mod replay;
/// Saved reviews announcing their new revisions.
mod review;
/// The fold's state and the per-frame dispatch.
mod state;
/// Delegated agents and the calls nested under them.
mod subagent;
mod tool_approval;
/// Tool calls and their patches.
mod tool_call;
/// Opening, closing, and failing turns.
mod turn;

use state::{Change, FoldState, StepChange};

/// Collapse a session's protocol log into renderable messages.
///
/// Drives a [`FoldMachineImpl`] to the end of the log and takes what it
/// derived. The per-frame reports are discarded - a caller that wants them
/// pushes into the machine itself.
///
/// Total by construction: unrecognized and incomplete frames are logged
/// through [`FoldError`] rather than aborting the fold. See the module docs
/// for why.
#[must_use]
pub fn fold(log: impl IntoIterator<Item = AgentSessionLog>) -> Vec<FoldedMessage> {
    fold_machine(log).into_messages()
}

fn fold_machine(log: impl IntoIterator<Item = AgentSessionLog>) -> FoldMachineImpl {
    let mut machine = FoldMachineImpl::new();
    for entry in log {
        let _ = machine.push(entry);
    }
    machine
}

/// The incremental fold: push a session's log frames in one at a time and it
/// reports which message each changed.
///
/// Holds the fold's whole [`State`], including every message derived so far,
/// which is what makes it both the incremental fold and the store the
/// [`FoldEvent`]s borrow from. See the module docs for why the
/// machine rather than a batch fold.
///
/// Frames must be pushed in log order. A machine only ever grows, so a caller
/// tracking a live session keeps one per session and pushes for as long as
/// the session lasts.
///
/// `Clone` is what makes speculation possible: a
/// [`SpeculativeFold`](crate::domain::speculation::SpeculativeFold) forks the
/// confirmed machine and folds unconfirmed frames onto the copy.
#[derive(Debug, Clone, Default)]
pub struct FoldMachineImpl {
    state: FoldState,
    replay: replay::Replay,
}

impl FoldMachineImpl {
    /// A machine that has folded nothing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Fold a frame this client caused but the log has not confirmed. Every
    /// message it touches is marked [`FoldedMessage::pending`] until the
    /// confirmed frame is folded in its place - the ones it mints, and the
    /// ones it only resolves: an elicitation answer lands on the part the
    /// question already occupies in a message the log confirmed long ago.
    ///
    /// Bypasses the replay gate on purpose. That gate stages runtime-bound
    /// frames while the connection is down or a load is in flight, because a
    /// *logged* frame in that window may belong to a session that will never
    /// answer. A speculated frame is not logged traffic: it is what this
    /// client just asked for, and the whole point is to show it while the
    /// runtime is still booting - exactly when the gate would swallow it.
    pub fn push_speculative(&mut self, log: AgentSessionLog) -> Vec<FoldEvent<'_>> {
        self.state.speculative = true;
        let changes = self.state.step(log);
        self.state.speculative = false;
        for change in &changes {
            if let StepChange::Message(changed) = change
                && let Some(message) = self.state.messages.get_mut(changed.message)
            {
                message.pending = true;
            }
        }
        self.report(changes)
    }

    /// Turn a step's changes into events, refreshing the turn state first.
    fn report(&mut self, mut changes: Vec<StepChange>) -> Vec<FoldEvent<'_>> {
        // The turn state is a projection of everything the step touched, so
        // it is refreshed once per push rather than by every handler.
        if self.state.refresh_turn_state()
            && !changes
                .iter()
                .any(|change| matches!(change, StepChange::Metadata))
        {
            changes.push(StepChange::Metadata);
        }
        changes
            .into_iter()
            .filter_map(|change| match change {
                StepChange::Message(changed) => {
                    self.state
                        .messages
                        .get(changed.message)
                        .map(|message| match changed.kind {
                            Change::New => FoldEvent::NewMessage(Cow::Borrowed(message)),
                            Change::Updated => FoldEvent::MessageUpdate(Cow::Borrowed(message)),
                        })
                }
                StepChange::Metadata => Some(FoldEvent::MetadataUpdated(Cow::Borrowed(
                    &self.state.metadata,
                ))),
            })
            .collect()
    }

    /// The ACP session id the runtime answers to, once the log has shown it:
    /// the `session/new` or `session/load` that opened it, or any prompt
    /// addressed to it. What a synthesized frame has to name so the replay
    /// gate does not treat it as another session's traffic.
    #[must_use]
    pub fn acp_session_id(&self) -> Option<&SessionId> {
        self.state.acp_session.as_ref()
    }

    /// Whether the open turn has already been asked to stop. A cancel is a
    /// notification carrying no action id, so this is the only way to ask
    /// whether a stop is already reflected here.
    #[must_use]
    pub fn stop_requested(&self) -> bool {
        self.state
            .turn
            .as_ref()
            .is_some_and(|turn| turn.stop_requested)
    }

    /// Whether the question the agent asked under `request_id` has resolved.
    /// An answer rides on the agent's own request id, so a folded answer
    /// leaves no message under the answerer's action id - the question's
    /// outcome is what records that it landed.
    #[must_use]
    pub fn elicitation_answered(&self, request_id: &ElicitationRequestId) -> bool {
        self.state.elicitation_answered(request_id)
    }

    /// Every committed message, oldest first. A pending load is invisible here.
    /// The candidate remains in the machine so snapshot catch-up can continue
    /// through its eventual success or failure on the live stream.
    ///
    /// Includes the open turn's agent message, still being appended to. There
    /// is nothing to finalize: a message is complete the moment no further
    /// frame touches it.
    #[must_use]
    pub fn messages(&self) -> &[FoldedMessage] {
        &self.state.messages
    }

    /// Every message derived so far, giving up the machine.
    #[must_use]
    pub fn into_messages(self) -> Vec<FoldedMessage> {
        self.state.messages
    }

    /// Turn id the next prompt pushed into this machine will open.
    #[must_use]
    pub fn next_turn_id(&self) -> TurnId {
        TurnId(self.state.turns_opened)
    }

    /// Turn id a prompt sent under `action` will answer in: the unanswered
    /// turn an earlier send of the same action opened, when it is a resend
    /// after a failed delivery, else [`Self::next_turn_id`].
    #[must_use]
    pub fn turn_for_prompt(&self, action: AgentActionId) -> TurnId {
        self.state
            .resent_turn(action)
            .map_or_else(|| self.next_turn_id(), |(turn, _)| turn)
    }

    /// Session-level state derived so far, for callers that want state
    /// rather than [`FoldEvent::MetadataUpdated`] changes.
    #[must_use]
    pub fn metadata(&self) -> &SessionMetadata {
        &self.state.metadata
    }
}

impl FoldMachine for FoldMachineImpl {
    fn push(&mut self, log: AgentSessionLog) -> Vec<FoldEvent<'_>> {
        let notification_count = self.state.metadata.notifications.len();
        let noop_turn = self.state.metadata.noop_turn;
        let mut changes = match self.replay.step(&mut self.state, log) {
            replay::Outcome::Changes(changes) => changes,
            replay::Outcome::Staged => return Vec::new(),
            replay::Outcome::Replaced => {
                self.state.refresh_turn_state();
                return vec![
                    FoldEvent::MessagesReplaced(Cow::Borrowed(&self.state.messages)),
                    FoldEvent::MetadataUpdated(Cow::Borrowed(&self.state.metadata)),
                ];
            }
        };
        if notification_count != self.state.metadata.notifications.len()
            || noop_turn != self.state.metadata.noop_turn
        {
            changes.push(StepChange::Metadata);
        }
        self.report(changes)
    }
}

impl<T: LogRepo + Sync> FoldSession for T {
    /// Read the session's log through [`LogRepo`] and fold it.
    ///
    /// The one place [`fold`] meets storage: everywhere else in this crate
    /// only knows how to fold an iterator, never where it came from.
    async fn fold_session(
        &self,
        session: AgentSessionId,
    ) -> Result<Vec<FoldedMessage>, rootcause::Report> {
        let log = self.list_by_session(session).await?;
        Ok(fold(log))
    }

    async fn next_turn_id(
        &self,
        session: AgentSessionId,
        action: Option<AgentActionId>,
    ) -> Result<TurnId, rootcause::Report> {
        let log = self.list_by_session(session).await?;
        let machine = fold_machine(log);
        Ok(action.map_or_else(
            || machine.next_turn_id(),
            |action| machine.turn_for_prompt(action),
        ))
    }
}
