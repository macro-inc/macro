//! The sync streams open on one server task: at most one per user, so a
//! user's streams never race each other's lane state, and at most a fixed
//! number in all, which bounds the memory waiting streams hold.

use std::{
    collections::HashSet,
    hash::Hash,
    sync::{Mutex, MutexGuard, PoisonError},
};

#[cfg(test)]
mod test;

/// Why a stream may not open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Refusal {
    /// The user already has a stream open on this task.
    AlreadyOpen,
    /// The task holds its most open streams.
    Full,
}

/// Open streams by user.
#[derive(Debug)]
pub(super) struct OpenStreams<K> {
    users: Mutex<HashSet<K>>,
    capacity: usize,
}

/// An open stream; dropping it closes the stream.
#[derive(Debug)]
pub(super) struct OpenStream<K: Hash + Eq + 'static> {
    streams: &'static OpenStreams<K>,
    user: K,
}

impl<K: Hash + Eq + Clone> OpenStreams<K> {
    pub(super) fn new(capacity: usize) -> Self {
        Self {
            users: Mutex::new(HashSet::new()),
            capacity,
        }
    }

    /// Opens a stream for `user`, unless they have one or the task is full.
    pub(super) fn try_open(&'static self, user: K) -> Result<OpenStream<K>, Refusal> {
        let mut users = self.lock();
        if users.contains(&user) {
            return Err(Refusal::AlreadyOpen);
        }
        if users.len() >= self.capacity {
            return Err(Refusal::Full);
        }
        users.insert(user.clone());
        Ok(OpenStream {
            streams: self,
            user,
        })
    }

    /// Streams open now.
    pub(super) fn len(&self) -> usize {
        self.lock().len()
    }

    /// The users, also after a panic elsewhere left the lock poisoned: every
    /// state of the set is valid.
    fn lock(&self) -> MutexGuard<'_, HashSet<K>> {
        self.users.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<K: Hash + Eq + 'static> Drop for OpenStream<K> {
    fn drop(&mut self) {
        self.streams
            .users
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&self.user);
    }
}
