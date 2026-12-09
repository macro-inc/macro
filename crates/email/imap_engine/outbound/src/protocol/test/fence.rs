//! A submission fence that records what the transport asked of it.
use imap_engine_core::{models::Error, ports::SubmissionFence};

#[derive(Default)]
pub(crate) struct TestFence {
    /// Refuse the terminator with this error.
    pub(crate) refuse: Option<Error>,
    pub(crate) terminated: u32,
    pub(crate) accepted: u32,
}

#[async_trait::async_trait]
impl SubmissionFence for TestFence {
    async fn before_terminator(&mut self) -> Result<(), Error> {
        if let Some(error) = self.refuse {
            return Err(error);
        }
        self.terminated += 1;
        Ok(())
    }
    async fn accepted(&mut self) {
        self.accepted += 1;
    }
}

/// An APPEND gate that always opens and counts how often.
#[derive(Default)]
pub(crate) struct TestGate {
    pub(crate) opened: u32,
}

#[async_trait::async_trait]
impl imap_engine_core::ports::AppendGate for TestGate {
    async fn open(&mut self) -> Result<(), Error> {
        self.opened += 1;
        Ok(())
    }
}
