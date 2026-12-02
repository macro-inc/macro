//! Direct-message identity and batch commands.

use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use std::collections::HashSet;

#[cfg(test)]
mod test;

/// The direct messages a user is still in whose only other active member is
/// one person.
///
/// It exists for agent teammates' status line: agent_harness_service reads
/// an agent's 1:1 direct messages to learn who views one and push the
/// agent's changed line to them. A teammate's direct messages are ordinary
/// user direct messages, so the read lives here. Read-only.
pub trait OneToOneDms: Send + Sync + 'static {
    /// Storage failure.
    type Err: std::error::Error + Send + Sync + 'static;

    /// At most `limit` of them, most recently updated first.
    fn one_to_one_dms(
        &self,
        user: &MacroUserIdStr<'_>,
        limit: u16,
    ) -> impl std::future::Future<Output = Result<Vec<uuid::Uuid>, Self::Err>> + Send;
}

/// Error returned when both sides of a direct-message pair are the same user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a direct message requires two distinct users")]
pub struct SelfDm;

/// Two distinct users that identify one direct message. `(a, b)` equals `(b, a)`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DmPair {
    lo: MacroUserIdStr<'static>,
    hi: MacroUserIdStr<'static>,
}

impl DmPair {
    /// Construct a pair of distinct users. Argument order does not matter.
    pub fn new(a: MacroUserIdStr<'_>, b: MacroUserIdStr<'_>) -> Result<Self, SelfDm> {
        match a.as_ref().cmp(b.as_ref()) {
            std::cmp::Ordering::Less => Ok(Self {
                lo: a.into_owned(),
                hi: b.into_owned(),
            }),
            std::cmp::Ordering::Greater => Ok(Self {
                lo: b.into_owned(),
                hi: a.into_owned(),
            }),
            std::cmp::Ordering::Equal => Err(SelfDm),
        }
    }

    /// Return one side of the pair.
    pub fn lo(&self) -> &MacroUserIdStr<'static> {
        &self.lo
    }

    /// Return the other side of the pair.
    pub fn hi(&self) -> &MacroUserIdStr<'static> {
        &self.hi
    }
}

/// One direct message to ensure: the pair of users and who owns the DM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnsureDm {
    pub(crate) pair: DmPair,
    pub(crate) owner: MacroUserIdStr<'static>,
}

impl EnsureDm {
    /// The two users the DM is between.
    pub fn pair(&self) -> &DmPair {
        &self.pair
    }

    /// The user who owns the DM.
    pub fn owner(&self) -> &MacroUserIdStr<'static> {
        &self.owner
    }
}

/// An opaque batch of direct messages to ensure.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnsureDms {
    requests: Vec<EnsureDm>,
}

impl EnsureDms {
    // Only the service consumes a batch, and that lives behind `ports`.
    #[cfg(feature = "ports")]
    /// The batch as one request per DM to ensure.
    pub fn into_requests(self) -> Vec<EnsureDm> {
        self.requests
    }
}

/// Build the direct-message star for one joining member and a team roster.
pub fn ensure_dms_for_joining_member(
    joiner: MacroUserIdStr<'static>,
    roster: impl IntoIterator<Item = MacroUserIdStr<'static>>,
) -> EnsureDms {
    let teammates = roster
        .into_iter()
        .filter(|user_id| user_id != &joiner)
        .collect::<HashSet<_>>();
    let mut requests = teammates
        .into_iter()
        .map(|teammate| EnsureDm {
            pair: DmPair::new(joiner.clone(), teammate)
                .expect("joining member was removed from the roster"),
            owner: joiner.clone(),
        })
        .collect::<Vec<_>>();
    sort_requests(&mut requests);
    EnsureDms { requests }
}

/// Build the complete direct-message clique for a team roster.
pub fn ensure_dms_for_roster(
    roster: impl IntoIterator<Item = MacroUserIdStr<'static>>,
) -> EnsureDms {
    let mut roster = roster
        .into_iter()
        .collect::<HashSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    roster.sort_by(|a, b| a.as_ref().cmp(b.as_ref()));

    let mut requests =
        Vec::with_capacity(roster.len().saturating_mul(roster.len().saturating_sub(1)) / 2);
    for (index, lo) in roster.iter().enumerate() {
        for hi in &roster[index + 1..] {
            requests.push(EnsureDm {
                pair: DmPair::new(lo.clone(), hi.clone()).expect("roster users are distinct"),
                owner: lo.clone(),
            });
        }
    }
    EnsureDms { requests }
}

fn sort_requests(requests: &mut [EnsureDm]) {
    requests.sort_by(|a, b| {
        a.pair
            .lo()
            .as_ref()
            .cmp(b.pair.lo().as_ref())
            .then_with(|| a.pair.hi().as_ref().cmp(b.pair.hi().as_ref()))
    });
}

/// Counts produced by a direct-message ensure batch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EnsureDmsSummary {
    /// Direct-message channels created by the batch.
    pub created: usize,
    /// Direct-message pairs that already had a channel.
    pub existing: usize,
    /// Direct-message pairs that could not be ensured.
    pub failed: usize,
}
