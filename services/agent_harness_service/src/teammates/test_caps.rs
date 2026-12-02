//! Spending caps for the brain routes' tests.

use std::{future::Future, pin::Pin, sync::Mutex};

use teammate_billing::domain::ports::{CapCall, CapRefusal, SpendingCap};
use uuid::Uuid;

/// A cap that lets a call through, unless the month is `reached` and the call
/// names a wake other than `finishing`; keeps the wakes it was asked about.
#[derive(Default)]
pub(crate) struct FixedCap {
    pub(crate) reached: bool,
    pub(crate) finishing: Option<Uuid>,
    pub(crate) asked: Mutex<Vec<Option<Uuid>>>,
}

impl FixedCap {
    /// The month is reached, and no wake is finishing.
    pub(crate) fn reached() -> Self {
        Self {
            reached: true,
            ..Self::default()
        }
    }
}

impl SpendingCap for FixedCap {
    fn check<'a>(
        &'a self,
        call: CapCall<'a>,
    ) -> Pin<Box<dyn Future<Output = Result<(), CapRefusal>> + Send + 'a>> {
        let wake = call.wake.map(|wake| wake.0);
        self.asked.lock().unwrap().push(wake);
        let open = !self.reached || (wake.is_some() && wake == self.finishing);
        Box::pin(async move {
            if open {
                Ok(())
            } else {
                Err(CapRefusal::Reached)
            }
        })
    }
}
