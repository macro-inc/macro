//! [`AGENT_PERMISSIONS_FLAG`] per person, read from PostHog and kept, so the
//! paths that ask (every person-owned agent turn, the internal and public
//! MCP, `ExecuteCode`, the `/agent-permissions` API) don't wait on PostHog:
//! once anything is known for a person they never wait again, and the first
//! read waits at most [`FLAG_READ_TIMEOUT`].

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agent_permissions_core::AGENT_PERMISSIONS_FLAG;
use agent_permissions_core::ports::PermissionsRollout;
use cowlike::CowLike;
use feature_flags_core::{FeatureFlags, FlagSnapshot};
use macro_user_id::user_id::MacroUserIdStr;
use tokio::time::Instant;
use tokio_util::task::TaskTracker;
use tracing::Instrument;

#[cfg(test)]
mod test;

/// The longest a person's first read waits on PostHog; a slower read counts
/// as failed, and a failed first read is off until a refresh succeeds. It
/// covers a call that opens a new connection to PostHog (each replica's first
/// reads after a deploy, or after an idle spell), which often takes longer
/// than 300 ms: at 300 ms those reads failed and the person's
/// `/agent-permissions` requests went to the flag-off router (a bare 404 the
/// browser reports as a network error) for [`FLAG_FAILURE_TTL`]. A person
/// waits on it at most once per process.
pub const FLAG_READ_TIMEOUT: Duration = Duration::from_secs(2);
/// The longest a background refresh waits on PostHog. Nobody waits on it,
/// so it may take longer than [`FLAG_READ_TIMEOUT`], but it ends: a hanging
/// PostHog can't keep refreshes open.
pub const FLAG_REFRESH_TIMEOUT: Duration = Duration::from_secs(3);
/// How long a person's flag value is used before it is refreshed.
pub const FLAG_TTL: Duration = Duration::from_secs(60);
/// How long a failed read's answer is used before it is refreshed.
pub const FLAG_FAILURE_TTL: Duration = Duration::from_secs(10);
/// How long a value read before a PostHog outage still stands during it.
/// Past it the person is off, so turning the flag off (a kill switch) takes
/// effect within this long even while PostHog is down.
pub const LAST_KNOWN_TTL: Duration = Duration::from_secs(60 * 60);
/// People whose answers are kept at once; past it, expired answers are
/// dropped, then all of them.
const PEOPLE: usize = 10_000;
/// Background refreshes in flight at once per cache. Past it a stale answer
/// is served without starting another; the next call tries again.
pub const MAX_REFRESHES: usize = 256;

/// One person's answer.
#[derive(Clone, Copy)]
struct Known {
    /// The answer.
    enabled: bool,
    /// Used without a refresh until then.
    until: Instant,
    /// The last value PostHog returned, and when.
    read: Option<(Instant, bool)>,
}

impl Known {
    /// The answer at `now`: an on that rests on a value read longer ago
    /// than [`LAST_KNOWN_TTL`] is off, even if no refresh could run since.
    fn at(self, now: Instant) -> bool {
        self.enabled
            && self
                .read
                .is_some_and(|(at, _)| now.duration_since(at) < LAST_KNOWN_TTL)
    }
}

/// [`AGENT_PERMISSIONS_FLAG`] for a person, cached per person,
/// stale-while-revalidate.
///
/// - No flag client (local stacks without PostHog): off for everyone.
/// - A person with any answer (read, or a failed read) gets it at once.
///   Past its TTL ([`FLAG_TTL`] for a read, [`FLAG_FAILURE_TTL`] for a
///   failure) a background task refreshes it: one per person at a time, at
///   most [`MAX_REFRESHES`] at once, each bounded by
///   [`FLAG_REFRESH_TIMEOUT`] and traced under the asking span.
/// - A person never read waits for a read, at most [`FLAG_READ_TIMEOUT`];
///   callers that miss together share it. A failure or timeout is cached as
///   off, so their next call doesn't wait.
/// - A failed read keeps the person's last value read while it is younger
///   than [`LAST_KNOWN_TTL`], else off. So an outage neither flips a gated
///   person back to ungated mid-rollout nor keeps them gated forever.
/// - Past 10,000 people with unexpired answers the cache is cleared, last
///   values read included.
///
/// Why a never-read person waits instead of being served off at once:
/// off means an ungated turn. For a person with the flag on, answering off
/// without asking would run their first turn (per replica, after each
/// restart or cache clear) outside their permissions, a bypass. So the only
/// latency the flag can add is one bounded wait per person per process;
/// flag-off people pay it too, and never again.
pub struct PermissionsFlag<Flags> {
    flags: Option<Arc<Flags>>,
    known: Arc<Mutex<HashMap<String, Known>>>,
    /// The first read in flight per person; held while reading.
    reading: Arc<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>>,
    /// People with a background refresh in flight.
    refreshing: Arc<Mutex<HashSet<String>>>,
    /// The background refreshes in flight.
    refreshes: TaskTracker,
}

impl<Flags> Clone for PermissionsFlag<Flags> {
    fn clone(&self) -> Self {
        Self {
            flags: self.flags.clone(),
            known: Arc::clone(&self.known),
            reading: Arc::clone(&self.reading),
            refreshing: Arc::clone(&self.refreshing),
            refreshes: self.refreshes.clone(),
        }
    }
}

impl<Flags> PermissionsFlag<Flags> {
    /// Read the flag from `flags`; with none, it is off for everyone.
    pub fn new(flags: Option<Flags>) -> Self {
        Self {
            flags: flags.map(Arc::new),
            known: Arc::default(),
            reading: Arc::default(),
            refreshing: Arc::default(),
            refreshes: TaskTracker::new(),
        }
    }

    /// The lock a first read for `key` holds.
    fn read_lock(&self, key: &str) -> Arc<tokio::sync::Mutex<()>> {
        match self.reading.lock() {
            Ok(mut reading) => Arc::clone(reading.entry(key.to_owned()).or_default()),
            Err(_) => Arc::default(),
        }
    }

    /// Forget `key`'s read lock once nobody else holds or waits on it.
    fn release_read_lock(&self, key: &str, lock: Arc<tokio::sync::Mutex<()>>) {
        if let Ok(mut reading) = self.reading.lock()
            && reading
                .get(key)
                .is_some_and(|held| Arc::ptr_eq(held, &lock) && Arc::strong_count(held) == 2)
        {
            reading.remove(key);
        }
    }

    fn lookup(&self, key: &str) -> Option<Known> {
        self.known
            .lock()
            .ok()
            .and_then(|known| known.get(key).copied())
    }

    fn store(&self, key: String, entry: Known, now: Instant) {
        if let Ok(mut known) = self.known.lock() {
            if known.len() >= PEOPLE && !known.contains_key(&key) {
                known.retain(|_, entry| entry.until > now);
                if known.len() >= PEOPLE {
                    known.clear();
                }
            }
            known.insert(key, entry);
        }
    }

    /// Turn a read's outcome into `key`'s answer and keep it.
    fn settle(
        &self,
        key: &str,
        loaded: Result<Result<FlagSnapshot, rootcause::Report>, tokio::time::error::Elapsed>,
        waited: Duration,
        span: &tracing::Span,
    ) -> bool {
        let now = Instant::now();
        let entry = match loaded {
            Ok(Ok(snapshot)) => {
                let enabled = snapshot.is_enabled(AGENT_PERMISSIONS_FLAG);
                Known {
                    enabled,
                    until: now + FLAG_TTL,
                    read: Some((now, enabled)),
                }
            }
            failed => {
                let error = match failed {
                    Ok(Err(error)) => format!("{error:?}"),
                    _ => format!("no answer within {waited:?}"),
                };
                // The latest value read, which a refresh that finished
                // meanwhile may have stored.
                let read = self.lookup(key).and_then(|entry| entry.read);
                let enabled = match read {
                    Some((at, enabled)) if now.duration_since(at) < LAST_KNOWN_TTL => {
                        tracing::warn!(parent: span, error, enabled, "could not read the agent permissions flag; using its last value");
                        enabled
                    }
                    _ => {
                        tracing::warn!(parent: span, error, "could not read the agent permissions flag and has no recent value; off");
                        false
                    }
                };
                Known {
                    enabled,
                    until: now + FLAG_FAILURE_TTL,
                    read,
                }
            }
        };
        span.record("enabled", entry.enabled);
        self.store(key.to_owned(), entry, now);
        entry.enabled
    }
}

/// Takes a person off the refreshing set when their refresh ends, however
/// it ends.
struct Refreshing {
    refreshing: Arc<Mutex<HashSet<String>>>,
    key: String,
}

impl Drop for Refreshing {
    fn drop(&mut self) {
        if let Ok(mut refreshing) = self.refreshing.lock() {
            refreshing.remove(&self.key);
        }
    }
}

impl<Flags: FeatureFlags + 'static> PermissionsFlag<Flags> {
    /// On for `user`.
    pub async fn enabled(&self, user: &MacroUserIdStr<'_>) -> bool {
        let Some(flags) = &self.flags else {
            return false;
        };
        let span = tracing::info_span!(
            "agent_permissions.flag",
            cache = tracing::field::Empty,
            enabled = tracing::field::Empty,
        );
        let key = user.as_ref().to_owned();
        if let Some(answer) = self.known_answer(user, &key, &span) {
            return answer;
        }
        let lock = self.read_lock(&key);
        let answer = {
            let _reading = lock.lock().instrument(span.clone()).await;
            match self.known_answer(user, &key, &span) {
                // A read finished while this caller waited.
                Some(answer) => answer,
                None => {
                    span.record("cache", "miss");
                    let loaded = tokio::time::timeout(FLAG_READ_TIMEOUT, flags.load(user))
                        .instrument(span.clone())
                        .await;
                    self.settle(&key, loaded, FLAG_READ_TIMEOUT, &span)
                }
            }
        };
        self.release_read_lock(&key, lock);
        answer
    }

    /// `key`'s answer if one is known, refreshing it in the background once
    /// it is past its TTL.
    fn known_answer(
        &self,
        user: &MacroUserIdStr<'_>,
        key: &str,
        span: &tracing::Span,
    ) -> Option<bool> {
        let entry = self.lookup(key)?;
        let now = Instant::now();
        let answer = entry.at(now);
        if entry.until > now {
            span.record("cache", "hit");
        } else {
            span.record("cache", "stale");
            self.refresh(user, key, span);
        }
        span.record("enabled", answer);
        Some(answer)
    }

    /// Start a background read for `key` unless one is in flight or
    /// [`MAX_REFRESHES`] are.
    fn refresh(&self, user: &MacroUserIdStr<'_>, key: &str, span: &tracing::Span) {
        let Some(flags) = self.flags.clone() else {
            return;
        };
        {
            let Ok(mut refreshing) = self.refreshing.lock() else {
                return;
            };
            if refreshing.contains(key) {
                return;
            }
            if self.refreshes.len() >= MAX_REFRESHES {
                tracing::warn!(
                    parent: span,
                    in_flight = self.refreshes.len(),
                    "too many agent permissions flag refreshes in flight; serving the cached answer"
                );
                return;
            }
            refreshing.insert(key.to_owned());
        }
        let done = Refreshing {
            refreshing: Arc::clone(&self.refreshing),
            key: key.to_owned(),
        };
        let this = self.clone();
        let user = user.copied().into_owned();
        // Linked, not parented: a child would hold the read's span open for
        // the whole refresh, so the turn's trace would show a stall that
        // never happened.
        let refresh_span = tracing::info_span!(
            parent: None,
            "agent_permissions.flag_refresh",
            enabled = tracing::field::Empty,
        );
        refresh_span.follows_from(span);
        self.refreshes.spawn(
            async move {
                let loaded = tokio::time::timeout(FLAG_REFRESH_TIMEOUT, flags.load(&user)).await;
                this.settle(
                    &done.key,
                    loaded,
                    FLAG_REFRESH_TIMEOUT,
                    &tracing::Span::current(),
                );
                drop(done);
            }
            .instrument(refresh_span),
        );
    }
}

impl<Flags> PermissionsRollout for PermissionsFlag<Flags>
where
    Flags: FeatureFlags + 'static,
{
    async fn enabled(&self, user: &MacroUserIdStr<'static>) -> bool {
        PermissionsFlag::enabled(self, user).await
    }
}
