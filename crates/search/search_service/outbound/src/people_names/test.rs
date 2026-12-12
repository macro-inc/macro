use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock};

use contacts_core::models::contact::{Contact, ContactId};
use contacts_core::models::people::{NamedPeopleQuery, PeopleSearchLimit, PersonMatch};
use contacts_core::ports::PeopleNamingService;
use futures::future::join_all;
use macro_user_id::user_id::{MacroUserId, MacroUserIdStr};
use rootcause::{Report, report};
use tokio::sync::watch;
use tracing::field::{Field, Visit};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::{Context, SubscriberExt as _};
use tracing_subscriber::registry::LookupSpan;

use super::{Answer, ContactsPeopleNames, Source};
use search_service_core::operator_names::SearchPeopleNames;

/// A lookup held to be polled before the read it waits on is released.
type Pending<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

fn user(id: &'static str) -> MacroUserIdStr<'static> {
    MacroUserIdStr(MacroUserId::parse_from_str(id).unwrap().lowercase())
}

/// A directory that answers every read with the same people, and says what
/// it was asked. With a gate, each read waits until the gate opens; the
/// first `failures` reads fail.
#[derive(Default)]
struct Directory {
    people: Vec<&'static str>,
    asked: Mutex<Vec<(String, String, u32)>>,
    gate: Option<watch::Receiver<bool>>,
    failures: Mutex<usize>,
}

impl PeopleNamingService for Directory {
    async fn people_named(
        &self,
        viewer: MacroUserIdStr<'_>,
        query: &NamedPeopleQuery,
        limit: PeopleSearchLimit,
    ) -> Result<Vec<PersonMatch>, Report> {
        self.asked.lock().unwrap().push((
            viewer.as_ref().to_string(),
            query.text().to_string(),
            u32::from(limit.get()),
        ));
        if let Some(gate) = &self.gate {
            gate.clone().wait_for(|open| *open).await.unwrap();
        }
        let fail = {
            let mut failures = self.failures.lock().unwrap();
            let fail = *failures > 0;
            *failures = failures.saturating_sub(1);
            fail
        };
        if fail {
            return Err(report!("canceling statement due to statement timeout").into_dynamic());
        }
        Ok(self
            .people
            .iter()
            .map(|id| PersonMatch {
                contact: Contact {
                    id: ContactId::for_viewer(&viewer, &user(id)),
                    user_id: user(id),
                    name: None,
                    lists: Vec::new(),
                },
                is_teammate: false,
                is_agent: false,
            })
            .collect())
    }
}

fn query(text: &str) -> NamedPeopleQuery {
    NamedPeopleQuery::new(text).unwrap()
}

fn limit() -> PeopleSearchLimit {
    PeopleSearchLimit::new(20).unwrap()
}

fn people(answer: &Answer) -> Vec<String> {
    answer.as_ref().unwrap().to_vec()
}

#[tokio::test]
async fn a_name_reaches_the_people_the_directory_names_each_once() {
    let directory = Arc::new(Directory {
        people: vec![
            "macro|Ana@Example.com",
            "macro|anabel@example.com",
            "macro|ana@example.com",
        ],
        ..Directory::default()
    });
    let names = ContactsPeopleNames::new(directory.clone());

    let people = names
        .people_named(user("macro|viewer@example.com"), "Ana", 20)
        .await
        .unwrap();

    assert_eq!(
        people,
        ["macro|ana@example.com", "macro|anabel@example.com"]
    );
    assert_eq!(
        *directory.asked.lock().unwrap(),
        [(
            "macro|viewer@example.com".to_string(),
            "Ana".to_string(),
            20
        )]
    );
}

#[tokio::test]
async fn text_that_names_nobody_reads_nothing() {
    let directory = Arc::new(Directory {
        people: vec!["macro|ana@example.com"],
        ..Directory::default()
    });
    let names = ContactsPeopleNames::new(directory.clone());

    for text in ["ana@example.com", "macro|ana@example.com", "!!"] {
        let people = names
            .people_named(user("macro|viewer@example.com"), text, 20)
            .await
            .unwrap();
        assert!(people.is_empty(), "{text}");
    }
    assert!(directory.asked.lock().unwrap().is_empty());
}

#[tokio::test]
async fn lookups_of_one_name_at_the_same_time_share_one_read() {
    let (open, gate) = watch::channel(false);
    let directory = Arc::new(Directory {
        people: vec!["macro|ana@example.com"],
        gate: Some(gate),
        ..Directory::default()
    });
    let names = ContactsPeopleNames::new(directory.clone());
    let (ana, limit) = (query("Ana"), limit());

    let mut lookups: Vec<Pending<'_, (Answer, Source)>> = (0..4)
        .map(|_| {
            Box::pin(names.lookup(user("macro|viewer@example.com"), &ana, limit)) as Pin<Box<_>>
        })
        .collect();
    for lookup in &mut lookups {
        assert!(futures::poll!(lookup.as_mut()).is_pending());
    }
    open.send(true).unwrap();
    let answers = join_all(lookups).await;

    assert_eq!(directory.asked.lock().unwrap().len(), 1);
    let sources: Vec<Source> = answers.iter().map(|(_, source)| *source).collect();
    assert_eq!(
        sources,
        [Source::Miss, Source::Joined, Source::Joined, Source::Joined]
    );
    for (answer, _) in &answers {
        assert_eq!(people(answer), ["macro|ana@example.com"]);
    }
}

#[tokio::test]
async fn a_name_looked_up_again_is_answered_without_a_read() {
    let directory = Arc::new(Directory {
        people: vec!["macro|ana@example.com"],
        ..Directory::default()
    });
    let names = ContactsPeopleNames::new(directory.clone());
    let viewer = user("macro|viewer@example.com");

    let (first, first_source) = names.lookup(viewer.clone(), &query("Ana"), limit()).await;
    let (again, again_source) = names.lookup(viewer.clone(), &query(" Ana "), limit()).await;

    assert_eq!((first_source, again_source), (Source::Miss, Source::Hit));
    assert_eq!(people(&first), people(&again));
    assert_eq!(directory.asked.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn each_viewer_name_and_cap_has_its_own_read() {
    let directory = Arc::new(Directory {
        people: vec!["macro|ana@example.com"],
        ..Directory::default()
    });
    let names = ContactsPeopleNames::new(directory.clone());
    let viewer = user("macro|viewer@example.com");
    let other = user("macro|other@example.com");

    for (who, text, cap) in [
        (&viewer, "Ana", 20),
        (&other, "Ana", 20),
        (&viewer, "ana", 20),
        (&viewer, "Ana", 5),
    ] {
        let cap = PeopleSearchLimit::new(cap).unwrap();
        let (_, source) = names.lookup(who.clone(), &query(text), cap).await;
        assert_eq!(source, Source::Miss, "{text}");
    }
    assert_eq!(directory.asked.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn a_read_whose_lookups_were_all_cancelled_keeps_running_for_the_next() {
    let (open, gate) = watch::channel(false);
    let directory = Arc::new(Directory {
        people: vec!["macro|ana@example.com"],
        gate: Some(gate),
        ..Directory::default()
    });
    let names = ContactsPeopleNames::new(directory.clone());
    let viewer = user("macro|viewer@example.com");
    let (ana, limit) = (query("Ana"), limit());

    let mut cancelled = Box::pin(names.lookup(viewer.clone(), &ana, limit));
    assert!(futures::poll!(cancelled.as_mut()).is_pending());
    drop(cancelled);

    let mut next = Box::pin(names.lookup(viewer.clone(), &ana, limit));
    assert!(futures::poll!(next.as_mut()).is_pending());
    open.send(true).unwrap();
    let (answer, source) = next.await;

    assert_eq!(source, Source::Joined);
    assert_eq!(people(&answer), ["macro|ana@example.com"]);
    assert_eq!(directory.asked.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_failed_read_reaches_every_lookup_waiting_on_it_and_is_not_kept() {
    let (open, gate) = watch::channel(false);
    let directory = Arc::new(Directory {
        people: vec!["macro|ana@example.com"],
        gate: Some(gate),
        failures: Mutex::new(1),
        ..Directory::default()
    });
    let names = ContactsPeopleNames::new(directory.clone());
    let viewer = user("macro|viewer@example.com");

    let mut lookups: Vec<Pending<'_, Result<Vec<String>, Report>>> = (0..2)
        .map(|_| Box::pin(names.people_named(viewer.clone(), "Ana", 20)) as Pin<Box<_>>)
        .collect();
    for lookup in &mut lookups {
        assert!(futures::poll!(lookup.as_mut()).is_pending());
    }
    open.send(true).unwrap();
    for answer in join_all(lookups).await {
        assert!(answer.is_err());
    }
    assert_eq!(directory.asked.lock().unwrap().len(), 1);

    let (answer, source) = names.lookup(viewer.clone(), &query("Ana"), limit()).await;
    assert_eq!(source, Source::Miss);
    assert_eq!(people(&answer), ["macro|ana@example.com"]);
    assert_eq!(directory.asked.lock().unwrap().len(), 2);
}

/// The `cache` values recorded on this thread's lookup spans.
#[derive(Clone, Default)]
struct CacheField(Arc<Mutex<Vec<String>>>);

impl CacheField {
    /// Captures until the guard drops.
    fn install(&self) -> tracing::subscriber::DefaultGuard {
        // A process default that takes every span, so a callsite another
        // test's thread reaches first is not cached as disabled for this one.
        static PROCESS_DEFAULT: OnceLock<()> = OnceLock::new();
        PROCESS_DEFAULT.get_or_init(|| {
            let _ = tracing::subscriber::set_global_default(tracing_subscriber::registry());
        });
        let guard =
            tracing::subscriber::set_default(tracing_subscriber::registry().with(self.clone()));
        tracing::callsite::rebuild_interest_cache();
        guard
    }
}

impl<S> Layer<S> for CacheField
where
    S: tracing::Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_record(
        &self,
        id: &tracing::span::Id,
        values: &tracing::span::Record<'_>,
        ctx: Context<'_, S>,
    ) {
        if ctx
            .span(id)
            .is_some_and(|span| span.name() == "search.people_named")
        {
            values.record(&mut CacheValue(&self.0));
        }
    }
}

struct CacheValue<'a>(&'a Mutex<Vec<String>>);

impl Visit for CacheValue<'_> {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "cache" {
            self.0.lock().unwrap().push(value.to_string());
        }
    }

    fn record_debug(&mut self, _field: &Field, _value: &dyn std::fmt::Debug) {}
}

#[tokio::test]
async fn each_lookup_span_says_whether_it_read_joined_or_was_kept() {
    let recorded = CacheField::default();
    let _capture = recorded.install();
    let (open, gate) = watch::channel(false);
    let directory = Arc::new(Directory {
        people: vec!["macro|ana@example.com"],
        gate: Some(gate),
        ..Directory::default()
    });
    let names = ContactsPeopleNames::new(directory.clone());
    let viewer = user("macro|viewer@example.com");

    let mut lookups: Vec<Pending<'_, Result<Vec<String>, Report>>> = (0..2)
        .map(|_| Box::pin(names.people_named(viewer.clone(), "Ana", 20)) as Pin<Box<_>>)
        .collect();
    for lookup in &mut lookups {
        assert!(futures::poll!(lookup.as_mut()).is_pending());
    }
    open.send(true).unwrap();
    join_all(lookups).await;
    names.people_named(viewer.clone(), "Ana", 20).await.unwrap();

    let mut values = recorded.0.lock().unwrap().clone();
    values.sort();
    assert_eq!(values, ["hit", "joined", "miss"]);
}
