//! The people a name typed into a search operator names, read from the
//! viewer's contact directory by the contact search's "named by" rule.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use cached::{Cached as _, TimedSizedCache};
use contacts_core::models::people::{NamedPeopleQuery, PeopleSearchLimit};
use contacts_core::ports::PeopleNamingService;
use macro_user_id::cowlike::CowLike as _;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use rootcause::markers::{Cloneable, Dynamic};
use single_flight::SingleFlight;

use search_service_core::operator_names::SearchPeopleNames;

#[cfg(test)]
mod test;

/// How long a viewer's answer for a name is kept. Agents send several
/// searches with the same name at once and again within the minute, and
/// each answer is a read of the viewer's whole directory.
const KEPT_FOR_SECONDS: u64 = 60;

/// The most answers kept at once, across viewers. Each holds at most a
/// search's people cap of ids.
const MAX_KEPT_ANSWERS: usize = 2_048;

/// A viewer, the name as typed (trimmed) and the people cap.
type Key = (MacroUserIdStr<'static>, String, u8);
type People = Arc<[String]>;
type Answer = Result<People, Report<Dynamic, Cloneable>>;

/// [`SearchPeopleNames`] over the directory reads the app composes, so a
/// name names the people `contactsNamedBy` named for that viewer at most
/// [`KEPT_FOR_SECONDS`] ago.
///
/// A viewer's answer for a name is kept for [`KEPT_FOR_SECONDS`], and
/// lookups that miss at the same time share one read. The read runs to its
/// end and keeps its answer even when every lookup waiting on it is
/// cancelled, so a search abandoned as the user keeps typing still answers
/// the next one. A failed read is not kept: every lookup waiting on it gets
/// the error and the next one reads again. Both are per instance, so the key
/// leaves out the directory.
pub struct ContactsPeopleNames<R> {
    directory: Arc<R>,
    kept: Arc<Mutex<TimedSizedCache<Key, People>>>,
    running: SingleFlight<Key, Answer>,
}

impl<R> ContactsPeopleNames<R> {
    /// Names people from `directory`, keeping nothing yet.
    pub fn new(directory: Arc<R>) -> Self {
        Self {
            directory,
            kept: Arc::new(Mutex::new(TimedSizedCache::with_size_and_lifespan(
                MAX_KEPT_ANSWERS,
                KEPT_FOR_SECONDS,
            ))),
            running: SingleFlight::new(),
        }
    }
}

/// Where a lookup's answer came from, as the span's `cache` field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "lowercase")]
enum Source {
    /// Kept from an earlier read.
    Hit,
    /// This lookup's own read.
    Miss,
    /// A read another lookup started.
    Joined,
}

impl<R: PeopleNamingService> ContactsPeopleNames<R> {
    async fn lookup(
        &self,
        viewer: MacroUserIdStr<'_>,
        query: &NamedPeopleQuery,
        limit: PeopleSearchLimit,
    ) -> (Answer, Source) {
        let key: Key = (viewer.into_owned(), query.text().to_owned(), limit.get());
        if let Some(people) = lock(&self.kept).cache_get(&key) {
            return (Ok(Arc::clone(people)), Source::Hit);
        }

        let started = AtomicBool::new(false);
        let read = || {
            started.store(true, Ordering::Relaxed);
            let directory = Arc::clone(&self.directory);
            let kept = Arc::clone(&self.kept);
            let key = key.clone();
            let query = query.clone();
            async move {
                let people = directory
                    .people_named(key.0.clone(), &query, limit)
                    .await
                    .map_err(Report::into_cloneable)?;
                let mut ids: Vec<String> = Vec::with_capacity(people.len());
                for person in people {
                    let id = person.contact.user_id.as_ref().to_lowercase();
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
                let people: People = ids.into();
                lock(&kept).cache_set(key, Arc::clone(&people));
                Ok(people)
            }
        };
        // Boxed so the read adds one pointer, not its state machine, to every
        // caller's future up the stack.
        let answer = Box::pin(self.running.run_to_completion(key.clone(), read)).await;
        let source = if started.load(Ordering::Relaxed) {
            Source::Miss
        } else {
            Source::Joined
        };
        (answer, source)
    }
}

#[async_trait::async_trait]
impl<R: PeopleNamingService> SearchPeopleNames for ContactsPeopleNames<R> {
    #[tracing::instrument(
        name = "search.people_named",
        skip_all,
        fields(cache = tracing::field::Empty, result_count = tracing::field::Empty)
    )]
    async fn people_named(
        &self,
        viewer: MacroUserIdStr<'_>,
        name: &str,
        limit: usize,
    ) -> Result<Vec<String>, Report> {
        let Some(query) = NamedPeopleQuery::new(name).filter(NamedPeopleQuery::names_anyone) else {
            return Ok(Vec::new());
        };
        let Some(limit) = PeopleSearchLimit::new(u32::try_from(limit).unwrap_or(u32::MAX)) else {
            return Ok(Vec::new());
        };
        let (answer, source) = self.lookup(viewer, &query, limit).await;
        let span = tracing::Span::current();
        span.record("cache", <&'static str>::from(source));
        let people = answer.map_err(|error| {
            error
                .context("the directory read for a name failed")
                .into_dynamic()
        })?;
        span.record("result_count", people.len());
        Ok(people.to_vec())
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
