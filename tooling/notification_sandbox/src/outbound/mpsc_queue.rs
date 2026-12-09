//! In-process notification queue backed by a tokio mpsc channel.

use std::sync::Arc;

use notification_core::{
    models::queue_message::{QueueMessage, RawQueueMessage},
    ports::NotificationQueue,
};
use rootcause::Report;
use serde::Serialize;
use tokio::sync::{Mutex, mpsc};
use uuid::Uuid;

/// In-process notification queue shared by ingress (publish) and egress (receive).
pub(crate) struct MpscQueue {
    tx: mpsc::UnboundedSender<RawQueueMessage>,
    rx: Arc<Mutex<mpsc::UnboundedReceiver<RawQueueMessage>>>,
}

impl MpscQueue {
    pub(crate) fn new() -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        Self {
            tx,
            rx: Arc::new(Mutex::new(rx)),
        }
    }
}

impl Clone for MpscQueue {
    fn clone(&self) -> Self {
        Self {
            tx: self.tx.clone(),
            rx: self.rx.clone(),
        }
    }
}

impl NotificationQueue for MpscQueue {
    async fn publish<'a, T: Serialize + Send + Sync, U: Serialize + Send + Sync>(
        &self,
        messages: Vec<QueueMessage<'a, T, U>>,
    ) -> Result<(), Report> {
        for message in messages {
            let json = serde_json::to_value(&message)?;
            let body = serde_json::from_value(json)?;
            let raw = RawQueueMessage {
                body,
                receipt_handle: Uuid::now_v7().to_string(),
            };
            self.tx.send(raw)?;
        }
        Ok(())
    }

    async fn receive_messages(&self) -> Result<Vec<RawQueueMessage>, Report> {
        let mut rx = self.rx.lock().await;
        let mut messages = Vec::new();
        while messages.len() < 10 {
            match rx.try_recv() {
                Ok(msg) => messages.push(msg),
                Err(mpsc::error::TryRecvError::Empty | mpsc::error::TryRecvError::Disconnected) => {
                    break;
                }
            }
        }
        Ok(messages)
    }

    async fn delete_message(&self, _receipt_handle: &str) -> Result<(), Report> {
        Ok(())
    }
}
