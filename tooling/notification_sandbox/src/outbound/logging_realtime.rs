//! Realtime sender that buffers delivery diagnostics onto the egress log channel.

use std::collections::HashSet;

use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use notification_core::ports::RealtimeSender;
use rootcause::Report;
use serde::Serialize;
use tokio::sync::mpsc;

/// Realtime sender that forwards delivery lines to the buffered stderr log channel.
pub(crate) struct LoggingRealtimeSender {
    egress_log_tx: mpsc::UnboundedSender<String>,
}

impl LoggingRealtimeSender {
    pub(crate) fn new(egress_log_tx: mpsc::UnboundedSender<String>) -> Self {
        Self { egress_log_tx }
    }
}

impl RealtimeSender for LoggingRealtimeSender {
    async fn send_notifications<'a, T: Serialize + Send + Sync>(
        &self,
        recipients: &[MacroUserIdStr<'a>],
        _notification: &T,
    ) -> Result<HashSet<MacroUserIdStr<'static>>, Report> {
        let _ = self.egress_log_tx.send(format!(
            "  [egress] Realtime: delivered to {} recipient(s)",
            recipients.len()
        ));
        Ok(recipients.iter().map(|r| r.clone().into_owned()).collect())
    }
}
