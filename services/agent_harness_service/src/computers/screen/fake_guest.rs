//! A computer's guest as the harness's guest command port sees it, for
//! tests: answers each command as told and records what it was sent.

use std::sync::{Arc, Mutex};

use hosted_runtimes::domain::guest::command::{
    GuestCommandError, GuestCommands, SharedGuestCommands,
};
use hosted_runtimes::domain::ids::ComputerId;
use teammate_guest_protocol::command::{Capability, GuestCommand, GuestOutcome};
use teammate_guest_protocol::frame::{Envelope, Progress};
use tokio::sync::mpsc::UnboundedSender;

type Answer = dyn Fn(&GuestCommand) -> Result<GuestOutcome, GuestCommandError> + Send + Sync;

/// The guest port, answering by its `answer`.
pub(crate) struct FakeGuestCommands {
    answer: Box<Answer>,
    /// Every command sent: its computer, deadline and command.
    sent: Mutex<Vec<(ComputerId, u64, GuestCommand)>>,
    /// Woken on each command.
    pub arrived: tokio::sync::Notify,
}

impl FakeGuestCommands {
    pub(crate) fn answering(
        answer: impl Fn(&GuestCommand) -> Result<GuestOutcome, GuestCommandError>
        + Send
        + Sync
        + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            answer: Box::new(answer),
            sent: Mutex::new(Vec::new()),
            arrived: tokio::sync::Notify::new(),
        })
    }

    pub(crate) fn shared(self: &Arc<Self>) -> SharedGuestCommands {
        Arc::clone(self) as SharedGuestCommands
    }

    /// The commands sent, in order.
    pub(crate) fn sent(&self) -> Vec<GuestCommand> {
        self.sent
            .lock()
            .unwrap()
            .iter()
            .map(|(_, _, command)| command.clone())
            .collect()
    }

    /// The deadlines of the commands sent, in order.
    pub(crate) fn deadlines(&self) -> Vec<u64> {
        self.sent
            .lock()
            .unwrap()
            .iter()
            .map(|(_, deadline, _)| *deadline)
            .collect()
    }
}

impl GuestCommands for FakeGuestCommands {
    async fn send(
        &self,
        computer_id: ComputerId,
        envelope: Envelope,
        _progress: UnboundedSender<Progress>,
    ) -> Result<GuestOutcome, GuestCommandError> {
        let answer = (self.answer)(&envelope.command);
        self.sent
            .lock()
            .unwrap()
            .push((computer_id, envelope.deadline_ms, envelope.command));
        self.arrived.notify_one();
        answer
    }

    async fn unsettled(
        &self,
        _computer_id: ComputerId,
        _capabilities: &[Capability],
    ) -> Result<bool, GuestCommandError> {
        Ok(false)
    }
}
