//! What one pushed frame changed.

use std::borrow::Cow;

use super::FoldedMessage;
use super::metadata::SessionMetadata;

#[cfg(test)]
mod test;

/// One change a pushed log frame implied. A push reports every change in
/// order; most frames report none.
///
/// Payloads are borrowed from the machine and carried whole rather than as
/// deltas: a consumer replaces what it holds under the same
/// [`FoldedMessage::id`], or replaces its metadata outright.
#[derive(Debug, Clone, PartialEq)]
pub enum FoldEvent<'a> {
    /// A message the machine had not derived before. Reported exactly once
    /// per message, before any update to it.
    NewMessage(Cow<'a, FoldedMessage>),
    /// A message the machine had already reported, whose content changed.
    MessageUpdate(Cow<'a, FoldedMessage>),
    /// A successful load atomically replaced the entire conversation. Consumers
    /// must remove old messages, including when this list is empty.
    MessagesReplaced(Cow<'a, [FoldedMessage]>),
    /// The metadata changed - restating identical metadata reports nothing.
    MetadataUpdated(Cow<'a, SessionMetadata>),
}

/// A fold event that owns whatever it carries.
pub type OwnedFoldEvent = FoldEvent<'static>;

impl FoldEvent<'_> {
    /// The message that changed, or `None` when this event is not about a
    /// message.
    #[must_use]
    pub fn message(&self) -> Option<&FoldedMessage> {
        match self {
            Self::NewMessage(message) | Self::MessageUpdate(message) => Some(message.as_ref()),
            Self::MetadataUpdated(_) | Self::MessagesReplaced(_) => None,
        }
    }

    /// Own the payload so this event can cross a task boundary.
    #[must_use]
    pub fn into_owned(self) -> OwnedFoldEvent {
        match self {
            Self::NewMessage(message) => FoldEvent::NewMessage(Cow::Owned(message.into_owned())),
            Self::MessageUpdate(message) => {
                FoldEvent::MessageUpdate(Cow::Owned(message.into_owned()))
            }
            Self::MessagesReplaced(messages) => {
                FoldEvent::MessagesReplaced(Cow::Owned(messages.into_owned()))
            }
            Self::MetadataUpdated(metadata) => {
                FoldEvent::MetadataUpdated(Cow::Owned(metadata.into_owned()))
            }
        }
    }
}

/// Collapse the changes a run of frames implied into the fewest events that
/// leave a reader in the same state, in the same order of first appearance.
///
/// A streamed reply reports the whole message once per frame, and the harness
/// flushes frames in runs of tens: pushing a run returned tens of copies of
/// one growing message, each a full payload the browser deserialized and
/// reconciled on its main thread. Since every message event carries the
/// message whole, only the last one for an id matters, so it takes the place
/// of the first, keeping that one's kind: a message new in this run stays
/// new. A replacement restates every message, so it drops the message events
/// before it and is never merged across. Only the last metadata survives, as
/// metadata is restated whole too.
#[must_use]
pub fn coalesce(events: Vec<OwnedFoldEvent>) -> Vec<OwnedFoldEvent> {
    let mut kept: Vec<OwnedFoldEvent> = Vec::with_capacity(events.len());
    for event in events {
        match event {
            FoldEvent::NewMessage(message) => merge(&mut kept, message, FoldEvent::NewMessage),
            FoldEvent::MessageUpdate(message) => {
                merge(&mut kept, message, FoldEvent::MessageUpdate);
            }
            FoldEvent::MessagesReplaced(messages) => {
                kept.retain(|event| matches!(event, FoldEvent::MetadataUpdated(_)));
                kept.push(FoldEvent::MessagesReplaced(messages));
            }
            FoldEvent::MetadataUpdated(metadata) => {
                kept.retain(|event| !matches!(event, FoldEvent::MetadataUpdated(_)));
                kept.push(FoldEvent::MetadataUpdated(metadata));
            }
        }
    }
    kept
}

/// Put `message` in the place of the latest event about it since the last
/// replacement, or append it as `event` when there is none.
fn merge(
    kept: &mut Vec<OwnedFoldEvent>,
    message: Cow<'static, FoldedMessage>,
    event: fn(Cow<'static, FoldedMessage>) -> OwnedFoldEvent,
) {
    let id = message.id();
    for earlier in kept.iter_mut().rev() {
        match earlier {
            FoldEvent::MessagesReplaced(_) => break,
            FoldEvent::NewMessage(slot) | FoldEvent::MessageUpdate(slot) if slot.id() == id => {
                *slot = message;
                return;
            }
            FoldEvent::NewMessage(_)
            | FoldEvent::MessageUpdate(_)
            | FoldEvent::MetadataUpdated(_) => {}
        }
    }
    kept.push(event(message));
}
