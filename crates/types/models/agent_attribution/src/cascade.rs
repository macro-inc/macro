//! A routine run's cascade: the run that work is part of, and the chain of
//! routines that led to it. It rides everything a run causes (signed token
//! claim, task-local attribution, Kafka envelope, agent session source), so
//! routine intake can tell which run started an event, how deep the chain
//! is, and whether a routine is already part of it, with no lookup.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uuid::Uuid;

/// The header an internal Macro service sends a run's cascade in, beside its
/// internal API key, when it acts for a run with that key instead of the
/// run's signed token (an agent's native routine tools). Read only from a
/// request whose internal key was verified; never from a user's.
pub const INTERNAL_CASCADE_HEADER: &str = "x-macro-internal-routine-cascade";

/// Longest chain a stamp can describe: the type's bound, above the default
/// depth limit routines enforce.
pub const MAX_CASCADE_PATH: usize = 8;

/// A path that is empty or longer than [`MAX_CASCADE_PATH`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a cascade path holds 1 to {MAX_CASCADE_PATH} routines, not {0}")]
pub struct InvalidCascadePath(pub usize);

/// The routines a chain went through, first to last. Never empty, at most
/// [`MAX_CASCADE_PATH`]. `Copy`, because [`crate::context::Attribution`] is a
/// `Copy` task-local. Serialized as an array of uuids.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct CascadePath {
    len: u8,
    routines: [Uuid; MAX_CASCADE_PATH],
}

impl CascadePath {
    /// The path of a chain's first run: its own routine alone.
    pub fn root(routine: Uuid) -> Self {
        let mut routines = [Uuid::nil(); MAX_CASCADE_PATH];
        routines[0] = routine;
        Self { len: 1, routines }
    }

    /// A path from its routines, first to last.
    pub fn new(routines: &[Uuid]) -> Result<Self, InvalidCascadePath> {
        if routines.is_empty() || routines.len() > MAX_CASCADE_PATH {
            return Err(InvalidCascadePath(routines.len()));
        }
        let mut stored = [Uuid::nil(); MAX_CASCADE_PATH];
        stored[..routines.len()].copy_from_slice(routines);
        Ok(Self {
            // At most MAX_CASCADE_PATH, checked above.
            len: routines.len() as u8,
            routines: stored,
        })
    }

    /// The routines, first to last.
    pub fn as_slice(&self) -> &[Uuid] {
        &self.routines[..usize::from(self.len)]
    }

    /// How many routines the chain went through.
    pub fn len(&self) -> usize {
        usize::from(self.len)
    }

    /// Never true: a path holds at least one routine.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The last routine: the one whose run the stamp describes.
    pub fn last(&self) -> Uuid {
        self.routines[usize::from(self.len.max(1)) - 1]
    }

    /// Whether `routine` is anywhere on the path.
    pub fn contains(&self, routine: Uuid) -> bool {
        self.as_slice().contains(&routine)
    }

    /// This path with `routine` appended; `None` when the path is full.
    pub fn push(&self, routine: Uuid) -> Option<Self> {
        let len = self.len();
        if len >= MAX_CASCADE_PATH {
            return None;
        }
        let mut next = *self;
        next.routines[len] = routine;
        next.len += 1;
        Some(next)
    }
}

impl std::fmt::Debug for CascadePath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.as_slice()).finish()
    }
}

impl Serialize for CascadePath {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.as_slice().serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for CascadePath {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let routines = Vec::<Uuid>::deserialize(deserializer)?;
        Self::new(&routines).map_err(serde::de::Error::custom)
    }
}

impl TryFrom<Vec<Uuid>> for CascadePath {
    type Error = InvalidCascadePath;

    fn try_from(routines: Vec<Uuid>) -> Result<Self, Self::Error> {
        Self::new(&routines)
    }
}

/// The routine run that work is part of, and the chain that led to it.
///
/// Chain id = `id`; the parent run of whatever this work starts = `run_id`;
/// the triggering routine = [`Cascade::routine_id`]; depth =
/// [`Cascade::depth`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Cascade {
    /// The chain's id: the id of the run that started it (depth 0).
    pub id: Uuid,
    /// The run doing the work: its claim token, history record id and Ask
    /// AI session id.
    pub run_id: Uuid,
    /// Routines from the chain's first to this run's own.
    pub path: CascadePath,
}

impl Cascade {
    /// The stamp of a run nothing else started: a chain of its own.
    pub fn root(run_id: Uuid, routine: Uuid) -> Self {
        Self {
            id: run_id,
            run_id,
            path: CascadePath::root(routine),
        }
    }

    /// The routine whose run this is: the path's last entry.
    pub fn routine_id(&self) -> Uuid {
        self.path.last()
    }

    /// Hops from the chain's first run: 0 for the first.
    pub fn depth(&self) -> u8 {
        // At most MAX_CASCADE_PATH - 1.
        (self.path.len().max(1) - 1) as u8
    }

    /// Whether `routine` is part of this chain.
    pub fn contains(&self, routine: Uuid) -> bool {
        self.path.contains(routine)
    }

    /// The stamp as [`INTERNAL_CASCADE_HEADER`]'s value: JSON.
    pub fn to_header(&self) -> Option<String> {
        serde_json::to_string(self).ok()
    }

    /// The stamp an [`INTERNAL_CASCADE_HEADER`] value carries; `None` when it
    /// doesn't parse or its path is empty or too long.
    pub fn from_header(value: &str) -> Option<Self> {
        serde_json::from_str(value).ok()
    }

    /// The stamp of a run of `routine` that this run starts. `None` when the
    /// path is full.
    pub fn child(&self, run_id: Uuid, routine: Uuid) -> Option<Self> {
        Some(Self {
            id: self.id,
            run_id,
            path: self.path.push(routine)?,
        })
    }
}

#[cfg(test)]
mod test;
