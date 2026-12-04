//! Move-stable message identity across folders and passes. Macro-specific: upstream
//! keys messages by folder and UID only.
//!
//! An arriving UID takes, in order: the draft id its Message-ID belongs to (Sent
//! copies of Macro sends), its X-GM-MSGID or EMAILID, the id of a pending-vanish
//! location or of a move reservation for its folder with the same fingerprint, or a
//! fresh id.
//! Macro's own MOVE with COPYUID writes the destination location directly, so it
//! never arrives here. A location that vanishes while a fresh-id arrival with its
//! fingerprint is less than `VANISHED_WINDOW` old (the destination was seen first)
//! hands its older id to that arrival.
use super::*;
use crate::domain::fingerprint::MessageFingerprint;
use crate::domain::ids::{FolderId, MessageId, UidValidity};

/// One location in a folder incarnation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Locator {
    /// Folder id.
    pub folder_id: FolderId,
    /// UIDVALIDITY.
    pub uid_validity: Option<UidValidity>,
    /// UID; 0 is a MOVE placeholder without COPYUID.
    pub uid: Option<Uid>,
}
impl Locator {
    /// The byte-ordered key shared with storage, used to choose among equal fingerprints.
    pub fn storage_key(&self) -> String {
        format!(
            "{}:{}:{}",
            self.folder_id,
            self.uid_validity.map_or(0, UidValidity::get),
            self.uid.map_or(0, Uid::get)
        )
    }
}

/// A UID the index has no location for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrival {
    /// Where it arrived.
    pub locator: Locator,
    /// X-GM-MSGID or EMAILID, as a message id.
    pub native_message_id: Option<MessageId>,
    /// Header, INTERNALDATE and size digest.
    pub fingerprint: MessageFingerprint,
    /// The draft whose frozen Message-ID this Sent copy carries.
    pub sent_draft: Option<MessageId>,
}

/// How an existing location can take part in matching.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateState {
    /// Vanished at `since`; matchable until `since + VANISHED_WINDOW`.
    PendingVanish {
        /// When the scan found it gone.
        since: DateTime<Utc>,
    },
    /// Macro's MOVE without COPYUID reserved this destination at `reserved_at`.
    MovePlaceholder {
        /// When the MOVE was made; the newest competing reservation wins.
        reserved_at: DateTime<Utc>,
    },
    /// Present on the server. `fresh_since` is set when it took a fresh id at
    /// that time; such a location can be relinked to an older vanished id.
    Live {
        /// When a fresh id was assigned, for arrivals within the window.
        fresh_since: Option<DateTime<Utc>>,
    },
}

/// An indexed location found by fingerprint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// Where.
    pub locator: Locator,
    /// Its logical message.
    pub message_id: MessageId,
    /// Its digest.
    pub fingerprint: MessageFingerprint,
    /// Matchability.
    pub state: CandidateState,
}

/// The identity chosen for one arrival.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    /// A Sent copy of this draft.
    Draft(MessageId),
    /// The provider's id.
    Native(MessageId),
    /// A moved message: take `message_id` and delete the consumed location.
    Linked {
        /// The older id.
        message_id: MessageId,
        /// The pending-vanish or placeholder location it replaces.
        consumed: Locator,
    },
    /// A new message.
    Fresh,
}

fn matchable(state: CandidateState, now: DateTime<Utc>) -> bool {
    match state {
        CandidateState::PendingVanish { since } => now < since + VANISHED_WINDOW,
        CandidateState::MovePlaceholder { .. } => true,
        CandidateState::Live { .. } => false,
    }
}

/// Choose identities for a batch of arrivals, in order. Each candidate and each
/// message id is claimed at most once. `live` holds the candidate messages that are
/// live in a current folder incarnation and `reserved_elsewhere` those with a move
/// reservation for another folder than the arrivals', both read exactly by the
/// caller. A move reservation is claimed only by an arrival in its destination
/// folder, the newest first. Pending evidence is claimed (greatest storage key
/// first, ahead of reservations) only when its message is neither live nor reserved
/// elsewhere: claiming it would merge an independent identical delivery into a
/// moved or live identity.
pub fn resolve(
    arrivals: &[Arrival],
    candidates: &[Candidate],
    live: &std::collections::BTreeSet<MessageId>,
    reserved_elsewhere: &std::collections::BTreeSet<MessageId>,
    now: DateTime<Utc>,
) -> Vec<Resolution> {
    let mut pool = std::collections::BTreeMap::<MessageFingerprint, Vec<&Candidate>>::new();
    let mut ordered = candidates
        .iter()
        .filter(|candidate| matchable(candidate.state, now))
        .filter(|candidate| match candidate.state {
            CandidateState::MovePlaceholder { .. } => true,
            _ => {
                !live.contains(&candidate.message_id)
                    && !reserved_elsewhere.contains(&candidate.message_id)
            }
        })
        .collect::<Vec<_>>();
    // Ascending preference: the last eligible candidate is claimed first.
    ordered.sort_by_cached_key(|candidate| match candidate.state {
        CandidateState::MovePlaceholder { reserved_at } => {
            // Equal times fall back to the message id, as the index read orders them.
            (
                0,
                reserved_at.timestamp_micros(),
                candidate.message_id.to_string(),
            )
        }
        _ => (1, 0, candidate.locator.storage_key()),
    });
    for candidate in ordered {
        pool.entry(candidate.fingerprint)
            .or_default()
            .push(candidate);
    }
    let eligible = |candidate: &Candidate, arrival: &Arrival| match candidate.state {
        CandidateState::MovePlaceholder { .. } => {
            candidate.locator.folder_id == arrival.locator.folder_id
        }
        _ => true,
    };
    let mut claimed = std::collections::BTreeSet::<&str>::new();
    arrivals
        .iter()
        .map(|arrival| {
            if let Some(draft) = &arrival.sent_draft {
                return Resolution::Draft(draft.clone());
            }
            if let Some(native) = &arrival.native_message_id {
                return Resolution::Native(native.clone());
            }
            let found = pool.get_mut(&arrival.fingerprint).and_then(|matches| {
                let position = matches.iter().rposition(|candidate| {
                    eligible(candidate, arrival) && !claimed.contains(candidate.message_id.as_str())
                })?;
                let candidate = matches.remove(position);
                claimed.insert(candidate.message_id.as_str());
                Some(candidate)
            });
            match found {
                Some(candidate) => Resolution::Linked {
                    message_id: candidate.message_id.clone(),
                    consumed: candidate.locator.clone(),
                },
                None => Resolution::Fresh,
            }
        })
        .collect()
}

/// A location that just vanished.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vanished {
    /// Where it was.
    pub locator: Locator,
    /// Its message.
    pub message_id: MessageId,
    /// Its digest.
    pub fingerprint: MessageFingerprint,
}

/// Give a recent fresh-id arrival the older id of a location that vanished later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relink {
    /// The vanished location.
    pub vanished: Locator,
    /// The arrival's location.
    pub location: Locator,
    /// The arrival's fresh id, removed.
    pub from_message_id: MessageId,
    /// The surviving older id.
    pub to_message_id: MessageId,
}

/// Relink vanished locations to recent fresh-id arrivals with their fingerprint.
/// A message still live elsewhere (in `live_elsewhere`, read exactly by the caller
/// without the vanished locations) is never relinked: that arrival is a copy.
pub fn relink(
    vanished: &[Vanished],
    candidates: &[Candidate],
    live_elsewhere: &std::collections::BTreeSet<MessageId>,
    now: DateTime<Utc>,
) -> Vec<Relink> {
    let mut taken = std::collections::BTreeSet::<&Locator>::new();
    let mut result = Vec::new();
    for gone in vanished {
        if live_elsewhere.contains(&gone.message_id) {
            continue;
        }
        let mut recent = candidates
            .iter()
            .filter(|candidate| {
                candidate.fingerprint == gone.fingerprint
                    && candidate.locator != gone.locator
                    && candidate.message_id != gone.message_id
                    && matches!(candidate.state, CandidateState::Live { fresh_since: Some(since) } if now < since + VANISHED_WINDOW)
                    && !taken.contains(&candidate.locator)
            })
            .collect::<Vec<_>>();
        recent.sort_by_cached_key(|candidate| candidate.locator.storage_key());
        if let Some(candidate) = recent.pop() {
            taken.insert(&candidate.locator);
            result.push(Relink {
                vanished: gone.locator.clone(),
                location: candidate.locator.clone(),
                from_message_id: candidate.message_id.clone(),
                to_message_id: gone.message_id.clone(),
            });
        }
    }
    result
}
