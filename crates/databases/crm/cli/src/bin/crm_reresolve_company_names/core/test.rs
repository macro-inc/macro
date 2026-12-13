use std::{
    collections::HashMap,
    future::pending,
    num::{NonZeroU16, NonZeroU32, NonZeroUsize},
    sync::{Arc, Mutex as StdMutex},
    time::Duration,
};

use crm_core::{
    company_metadata_resolver::{CompanyMetadataResolver, DomainResolution},
    model::DomainMetadata,
};
use rootcause::{Report, report};
use tokio::time::Instant;
use uuid::Uuid;

use super::*;

fn resolved(name: Option<&str>) -> DomainResolution {
    DomainResolution::Resolved(Box::new(DomainMetadata {
        name: name.map(ToOwned::to_owned),
        ..Default::default()
    }))
}

/// Refuses each listed name on its listed domain only, as today's rules
/// accept a name on the domain it spells.
#[derive(Default)]
struct FakeRules {
    refused: &'static [(&'static str, &'static str)],
}

impl NameRules for FakeRules {
    fn refuses(&self, domain: &str, name: &str) -> bool {
        self.refused.contains(&(domain, name))
    }
}

#[test]
fn outcome_keeps_the_stored_name_unless_a_usable_new_name_resolves() {
    let rules = FakeRules::default();
    let outcome = |name: &str, resolution| {
        super::outcome(&stored(1, "site.example.com", name), resolution, &rules)
    };
    assert_eq!(
        outcome("Welcome to Acme", DomainResolution::Unavailable),
        Outcome::FetchFailed
    );
    for unusable in [
        None,
        Some("  "),
        Some("|"),
        Some("—"),
        Some("\u{200b}"),
        Some("Acme\u{0}"),
        Some("Acme\u{1b}[2J"),
    ] {
        assert_eq!(
            outcome("Welcome to Acme", resolved(unusable)),
            Outcome::NoName,
            "{unusable:?}"
        );
    }
    assert_eq!(outcome("Acme", resolved(Some("Acme"))), Outcome::Unchanged);
    assert_eq!(
        outcome("Welcome to Acme", resolved(Some("Acme"))),
        Outcome::Changed {
            name: "Acme".to_owned(),
            kind: ChangeKind::LeadingTextCut,
        }
    );
}

#[test]
fn a_refused_stored_name_is_cleared_unless_the_site_gives_a_new_one() {
    let rules = FakeRules {
        refused: &[("site.example.com", "Index of /")],
    };
    let outcome = |domain: &str, resolution| {
        super::outcome(&stored(1, domain, "Index of /"), resolution, &rules)
    };
    assert_eq!(
        outcome("site.example.com", DomainResolution::Unavailable),
        Outcome::Cleared { fetch_failed: true }
    );
    for no_name in [None, Some("|")] {
        assert_eq!(
            outcome("site.example.com", resolved(no_name)),
            Outcome::Cleared {
                fetch_failed: false
            }
        );
    }
    assert_eq!(
        outcome("site.example.com", resolved(Some("Acme"))),
        Outcome::Changed {
            name: "Acme".to_owned(),
            kind: ChangeKind::Other,
        }
    );
    assert_eq!(
        outcome("indexof.example.com", DomainResolution::Unavailable),
        Outcome::FetchFailed
    );
    assert_eq!(
        outcome("indexof.example.com", resolved(None)),
        Outcome::NoName
    );
}

#[test]
fn change_kinds_name_cuts_only_at_separators_or_boilerplate() {
    let cases = [
        ("R&amp;D Labs", "R&D Labs", ChangeKind::HtmlCodesOnly),
        ("North&nbsp;Star", "North Star", ChangeKind::HtmlCodesOnly),
        ("ACME  labs", "Acme Labs", ChangeKind::CaseOrSpacing),
        ("Welcome to Acme", "Acme", ChangeKind::LeadingTextCut),
        (
            "Home - Acme Tools",
            "Acme Tools",
            ChangeKind::LeadingTextCut,
        ),
        ("Docs: Acme", "Acme", ChangeKind::LeadingTextCut),
        (
            "Acme – Tools for builders",
            "Acme",
            ChangeKind::TrailingTextCut,
        ),
        ("Acme | Home", "Acme", ChangeKind::TrailingTextCut),
        ("Acme, Inc.", "Acme", ChangeKind::TrailingTextCut),
        (
            "Fish &amp; Chips | Order online",
            "Fish & Chips",
            ChangeKind::TrailingTextCut,
        ),
        ("Acme Labs", "Acme", ChangeKind::Other),
        ("Acmeville", "Acme", ChangeKind::Other),
        ("The Acme Group", "Acme", ChangeKind::Other),
        ("Home | Acme | Tools", "Acme", ChangeKind::Other),
        ("Sign in", "Acme", ChangeKind::Other),
    ];
    for (old, new, kind) in cases {
        assert_eq!(change_kind(old, new), kind, "{old} -> {new}");
    }
}

fn change(old: &str, new: &str) -> PlannedChange {
    PlannedChange {
        directory_id: Uuid::now_v7(),
        domain: "site.example.com".to_owned(),
        old_name: old.to_owned(),
        new_name: Some(new.to_owned()),
        kind: change_kind(old, new),
    }
}

fn clear(old: &str) -> PlannedChange {
    PlannedChange {
        new_name: None,
        kind: ChangeKind::Cleared,
        ..change(old, "unused")
    }
}

#[test]
fn masks_hide_lengths_and_every_word_of_the_new_name() {
    let shown = |old: &str, new: &str| {
        let masked = masked_change(&change(old, new));
        (masked.old, masked.new.unwrap_or_default())
    };
    assert_eq!(
        shown("Welcome to Acme Tools", "Acme Tools"),
        ("Welcome to Xx Xx".to_owned(), "Xx Xx".to_owned())
    );
    assert_eq!(
        shown("Acme – Tools for builders", "Acme"),
        ("Xx – Xx xx xx".to_owned(), "Xx".to_owned())
    );
    assert_eq!(
        shown("Home | The Home Depot", "The Home Depot"),
        ("Xx | Xx Xx Xx".to_owned(), "Xx Xx Xx".to_owned())
    );
    assert_eq!(
        shown("AT&amp;T 24/7 | Home", "AT&T 24/7"),
        ("Xx&amp;Xx 9/9 | Home".to_owned(), "Xx&Xx 9/9".to_owned())
    );
    assert_eq!(
        shown("Caf\u{e9}\u{1b}[0m | Home", "Caf\u{e9}"),
        ("Xx?[9 | Home".to_owned(), "Xx".to_owned())
    );
    assert_eq!(
        masked_change(&clear("Welcome to Acme Home")),
        MaskedChange {
            old: "Welcome to Xx Home".to_owned(),
            new: None,
            kind: ChangeKind::Cleared,
        }
    );
}

#[test]
fn merge_plans_counts_a_shared_row_once_and_refuses_conflicts() {
    let rules = FakeRules {
        refused: &[("site.example.com", "Welcome to Acme")],
    };
    let planned = change("Welcome to Acme", "Acme");
    let merged = merge_plans([planned.clone(), planned.clone()], &rules).expect("same row twice");
    assert_eq!(merged, vec![planned.clone()]);

    let conflicting = PlannedChange {
        new_name: Some("Acme Inc".to_owned()),
        ..planned.clone()
    };
    assert!(merge_plans([planned.clone(), conflicting], &rules).is_err());
    let cleared = PlannedChange {
        directory_id: planned.directory_id,
        ..clear("Welcome to Acme")
    };
    assert!(merge_plans([planned.clone(), cleared.clone()], &rules).is_err());
    assert_eq!(
        merge_plans([cleared.clone()], &rules).ok(),
        Some(vec![cleared.clone()])
    );

    for new_name in [
        planned.old_name.clone(),
        "|".to_owned(),
        "Acme\u{0}".to_owned(),
    ] {
        let refused = PlannedChange {
            new_name: Some(new_name),
            ..planned.clone()
        };
        assert!(merge_plans([refused], &rules).is_err());
    }
    let clear_without_its_kind = PlannedChange {
        new_name: None,
        ..planned.clone()
    };
    let rename_marked_cleared = PlannedChange {
        kind: ChangeKind::Cleared,
        ..planned
    };
    assert!(merge_plans([clear_without_its_kind], &rules).is_err());
    assert!(merge_plans([rename_marked_cleared], &rules).is_err());

    let accepted_today = clear("Acme Dental");
    assert!(merge_plans([accepted_today], &rules).is_err());
}

/// Pages over a fixed list of stored names, recording each request.
struct FakePages {
    rows: Vec<StoredName>,
    requests: StdMutex<Vec<(Option<Uuid>, u16)>>,
    fail_after: Option<usize>,
}

impl FakePages {
    fn new(rows: Vec<StoredName>) -> Self {
        Self {
            rows,
            requests: StdMutex::new(Vec::new()),
            fail_after: None,
        }
    }

    fn requests(&self) -> Vec<(Option<Uuid>, u16)> {
        self.requests.lock().map(|r| r.clone()).unwrap_or_default()
    }
}

impl NamePages for FakePages {
    async fn page(&self, after: Option<Uuid>, limit: u16) -> Result<Vec<StoredName>, Report> {
        let pages = {
            let mut requests = self.requests.lock().map_err(|_| report!("poisoned"))?;
            requests.push((after, limit));
            requests.len()
        };
        if self.fail_after.is_some_and(|served| pages > served) {
            return Err(report!("page failed"));
        }
        Ok(self
            .rows
            .iter()
            .filter(|row| after.is_none_or(|after| row.directory_id > after))
            .take(usize::from(limit))
            .cloned()
            .collect())
    }
}

/// Answers each domain from a table; unknown domains fail to fetch. Records
/// when each fetch started, and holds `slow` for a second.
#[derive(Clone, Default)]
struct FakeResolver {
    names: Arc<HashMap<String, Option<String>>>,
    slow: Option<&'static str>,
    started: Arc<StdMutex<Vec<Instant>>>,
}

impl CompanyMetadataResolver for FakeResolver {
    async fn resolve(&self, domain: &str) -> DomainResolution {
        if let Ok(mut started) = self.started.lock() {
            started.push(Instant::now());
        }
        if self.slow == Some(domain) {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        match self.names.get(domain) {
            Some(name) => resolved(name.as_deref()),
            None => DomainResolution::Unavailable,
        }
    }
}

/// Keeps saved pages apart from rows still waiting for `page_done`.
#[derive(Default)]
struct RecordedPlan {
    saved: Vec<PlannedChange>,
    waiting: Vec<PlannedChange>,
    pages: usize,
    fail_page: Option<usize>,
}

impl PlanSink for RecordedPlan {
    fn record(&mut self, change: &PlannedChange) -> Result<(), Report> {
        self.waiting.push(change.clone());
        Ok(())
    }

    fn page_done(&mut self) -> Result<(), Report> {
        if self.fail_page == Some(self.pages + 1) {
            return Err(report!("disk full"));
        }
        self.pages += 1;
        self.saved.append(&mut self.waiting);
        Ok(())
    }
}

fn stored(index: u128, domain: &str, name: &str) -> StoredName {
    StoredName {
        directory_id: Uuid::from_u128(index),
        domain: domain.to_owned(),
        name: name.to_owned(),
    }
}

fn options(max_batches: Option<u32>) -> DryRunOptions {
    DryRunOptions {
        after: None,
        batch_size: 2,
        max_batches: max_batches.and_then(NonZeroU32::new),
        concurrency: NonZeroUsize::new(2).unwrap_or(NonZeroUsize::MIN),
        per_second: NonZeroU16::new(5).unwrap_or(NonZeroU16::MIN),
        sample_size: 10,
    }
}

/// Stored names today's rules refuse in [`fixture`].
const REFUSED: [(&str, &str); 2] = [
    ("listing.example.com", "Index of /"),
    ("parked.example.com", "Default page"),
];

fn fixture() -> (FakePages, FakeResolver) {
    let pages = FakePages::new(vec![
        stored(1, "welcome.example.com", "Welcome to Acme"),
        stored(2, "same.example.com", "Bolt"),
        stored(3, "blank.example.com", "Home | Cog"),
        stored(4, "down.example.com", "Dial – Clocks"),
        stored(5, "tagline.example.com", "Ember – Lamps for homes"),
        stored(6, "listing.example.com", "Index of /"),
        stored(7, "parked.example.com", "Default page"),
    ]);
    let names = HashMap::from([
        ("welcome.example.com".to_owned(), Some("Acme".to_owned())),
        ("same.example.com".to_owned(), Some("Bolt".to_owned())),
        ("blank.example.com".to_owned(), None),
        ("tagline.example.com".to_owned(), Some("Ember".to_owned())),
        ("listing.example.com".to_owned(), None),
    ]);
    (
        pages,
        FakeResolver {
            names: Arc::new(names),
            ..FakeResolver::default()
        },
    )
}

fn planned_ids(plan: &RecordedPlan) -> Vec<u128> {
    let mut ids: Vec<u128> = plan
        .saved
        .iter()
        .map(|row| row.directory_id.as_u128())
        .collect();
    ids.sort_unstable();
    ids
}

#[tokio::test(start_paused = true)]
async fn dry_run_plans_new_names_and_clears_and_counts_the_rest() {
    let (pages, resolver) = fixture();
    let mut plan = RecordedPlan::default();

    let (summary, ended) = dry_run(
        &pages,
        &resolver,
        &FakeRules { refused: &REFUSED },
        &mut plan,
        &options(None),
        pending(),
    )
    .await;

    assert_eq!(ended, Ended::Success);
    assert_eq!(
        (
            summary.selected,
            summary.fetch_failed,
            summary.no_name,
            summary.unchanged,
            summary.would_change,
            summary.would_clear,
            summary.would_clear_after_fetch_failed
        ),
        (7, 1, 1, 1, 2, 2, 1)
    );
    assert!(summary.complete);
    assert_eq!(summary.next_after, None);
    assert_eq!(summary.batches, 4);
    assert_eq!(plan.pages, 4);
    assert_eq!(pages.requests().len(), 4, "a short page is the last");
    assert_eq!(planned_ids(&plan), vec![1, 5, 6, 7]);
    assert!(plan.saved.iter().any(|row| {
        row.new_name.as_deref() == Some("Ember") && row.kind == ChangeKind::TrailingTextCut
    }));
    assert!(
        plan.saved
            .iter()
            .filter(|row| row.directory_id.as_u128() >= 6)
            .all(|row| row.new_name.is_none() && row.kind == ChangeKind::Cleared)
    );
    assert_eq!(
        summary.kinds,
        BTreeMap::from([
            (ChangeKind::LeadingTextCut, 1),
            (ChangeKind::TrailingTextCut, 1)
        ])
    );
    let mut sample = summary.sample.clone();
    sample.sort_by(|a, b| a.old.cmp(&b.old));
    assert_eq!(
        sample,
        vec![
            MaskedChange {
                old: "Welcome to Xx".to_owned(),
                new: Some("Xx".to_owned()),
                kind: ChangeKind::LeadingTextCut,
            },
            MaskedChange {
                old: "Xx of /".to_owned(),
                new: None,
                kind: ChangeKind::Cleared,
            },
            MaskedChange {
                old: "Xx page".to_owned(),
                new: None,
                kind: ChangeKind::Cleared,
            },
            MaskedChange {
                old: "Xx – Xx xx xx".to_owned(),
                new: Some("Xx".to_owned()),
                kind: ChangeKind::TrailingTextCut,
            },
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn dry_run_stops_after_max_batches_with_a_resume_point() {
    let (pages, resolver) = fixture();
    let mut plan = RecordedPlan::default();

    let (summary, ended) = dry_run(
        &pages,
        &resolver,
        &FakeRules { refused: &REFUSED },
        &mut plan,
        &options(Some(1)),
        pending(),
    )
    .await;

    assert_eq!(ended, Ended::Success);
    assert_eq!(summary.selected, 2);
    assert!(!summary.complete);
    assert_eq!(summary.next_after, Some(Uuid::from_u128(2)));
    assert_eq!(pages.requests(), vec![(None, 2)]);
}

#[tokio::test(start_paused = true)]
async fn a_failed_page_ends_the_run_where_it_can_resume() {
    let (mut pages, resolver) = fixture();
    pages.fail_after = Some(1);
    let mut plan = RecordedPlan::default();

    let (summary, ended) = dry_run(
        &pages,
        &resolver,
        &FakeRules { refused: &REFUSED },
        &mut plan,
        &options(None),
        pending(),
    )
    .await;

    assert_eq!(ended, Ended::Failed);
    assert_eq!(summary.next_after, Some(Uuid::from_u128(2)));
    assert_eq!(planned_ids(&plan), vec![1]);
}

#[tokio::test(start_paused = true)]
async fn a_page_the_plan_could_not_save_is_not_counted() {
    let (pages, resolver) = fixture();
    let mut plan = RecordedPlan {
        fail_page: Some(3),
        ..RecordedPlan::default()
    };

    let (summary, ended) = dry_run(
        &pages,
        &resolver,
        &FakeRules { refused: &REFUSED },
        &mut plan,
        &options(None),
        pending(),
    )
    .await;

    assert_eq!(ended, Ended::Failed);
    assert_eq!(
        (summary.batches, summary.selected, summary.would_change),
        (2, 4, 1)
    );
    assert_eq!(summary.next_after, Some(Uuid::from_u128(4)));
    assert_eq!(summary.sample.len(), 1);
}

#[tokio::test(start_paused = true)]
async fn an_interrupt_drops_the_page_in_flight() {
    let (pages, resolver) = fixture();
    let mut plan = RecordedPlan::default();

    // The first page's fetches start at 0 and 0.2 s, the second's at 0.4 and 0.6 s.
    let (summary, ended) = dry_run(
        &pages,
        &resolver,
        &FakeRules { refused: &REFUSED },
        &mut plan,
        &options(None),
        tokio::time::sleep(Duration::from_millis(500)),
    )
    .await;

    assert_eq!(ended, Ended::Interrupted);
    assert_eq!((summary.batches, summary.selected), (1, 2));
    assert!(!summary.complete);
    assert_eq!(summary.next_after, Some(Uuid::from_u128(2)));
    assert_eq!(planned_ids(&plan), vec![1]);
    assert!(plan.waiting.is_empty());
}

#[tokio::test(start_paused = true)]
async fn fetches_start_at_most_the_rate_a_second_even_after_a_slow_one() {
    let rows = (1..=6)
        .map(|index| stored(index, &format!("site{index}.example.com"), "Name"))
        .collect();
    let pages = FakePages::new(rows);
    let resolver = FakeResolver {
        slow: Some("site1.example.com"),
        ..FakeResolver::default()
    };
    let mut plan = RecordedPlan::default();

    let (summary, _) = dry_run(
        &pages,
        &resolver,
        &FakeRules::default(),
        &mut plan,
        &DryRunOptions {
            batch_size: 100,
            concurrency: NonZeroUsize::MIN,
            ..options(None)
        },
        pending(),
    )
    .await;

    assert_eq!(summary.selected, 6);
    let started = resolver
        .started
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    let gaps: Vec<Duration> = started.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert_eq!(gaps.len(), 5);
    assert!(
        gaps.iter().all(|gap| *gap >= Duration::from_millis(200)),
        "no burst after the slow fetch: {gaps:?}"
    );
}

/// Stores rows whose domain and old name match, like the compare-and-set
/// UPDATE.
struct FakeWriter {
    stored: StdMutex<HashMap<Uuid, Option<String>>>,
    fail_batch: Option<usize>,
    batches: StdMutex<usize>,
}

impl NameWriter for FakeWriter {
    async fn apply(&self, changes: &[PlannedChange]) -> Result<BatchWrites, Report> {
        let mut batches = self.batches.lock().map_err(|_| report!("poisoned"))?;
        *batches += 1;
        if self.fail_batch == Some(*batches) {
            return Err(report!("batch failed"));
        }
        let mut names = self.stored.lock().map_err(|_| report!("poisoned"))?;
        let mut written = BatchWrites::default();
        for change in changes {
            if let Some(name) = names.get_mut(&change.directory_id)
                && name.as_deref() == Some(change.old_name.as_str())
            {
                name.clone_from(&change.new_name);
                if change.new_name.is_some() {
                    written.renamed += 1;
                } else {
                    written.cleared += 1;
                }
            }
        }
        Ok(written)
    }
}

fn planned(index: u128, old: &str, new: &str) -> PlannedChange {
    PlannedChange {
        directory_id: Uuid::from_u128(index),
        ..change(old, new)
    }
}

#[tokio::test]
async fn apply_skips_rows_renamed_since_the_dry_run_and_is_safe_to_rerun() {
    let writer = FakeWriter {
        stored: StdMutex::new(HashMap::from([
            (Uuid::from_u128(1), Some("Welcome to Acme".to_owned())),
            (Uuid::from_u128(2), Some("Renamed since".to_owned())),
            (Uuid::from_u128(3), Some("Ember – Lamps".to_owned())),
            (Uuid::from_u128(4), Some("Index of /".to_owned())),
            (Uuid::from_u128(5), Some("Fern Labs".to_owned())),
        ])),
        fail_batch: None,
        batches: StdMutex::new(0),
    };
    let changes = vec![
        planned(1, "Welcome to Acme", "Acme"),
        planned(2, "Home | Bolt", "Bolt"),
        planned(3, "Ember – Lamps", "Ember"),
        PlannedChange {
            directory_id: Uuid::from_u128(4),
            ..clear("Index of /")
        },
        PlannedChange {
            directory_id: Uuid::from_u128(5),
            ..clear("Default page")
        },
    ];

    let (summary, ended) = apply(&writer, &changes, 2).await;
    assert_eq!(ended, Ended::Success);
    assert_eq!(
        summary,
        ApplySummary {
            planned: 5,
            renamed: 2,
            cleared: 1,
            skipped: 2,
            batches: 3,
            complete: true,
        }
    );

    let (again, _) = apply(&writer, &changes, 2).await;
    assert_eq!((again.renamed, again.cleared, again.skipped), (0, 0, 5));
    let stored = writer.stored.lock().map(|s| s.clone()).unwrap_or_default();
    assert_eq!(
        stored
            .get(&Uuid::from_u128(2))
            .cloned()
            .flatten()
            .as_deref(),
        Some("Renamed since")
    );
    assert_eq!(stored.get(&Uuid::from_u128(4)), Some(&None));
    assert_eq!(
        stored
            .get(&Uuid::from_u128(5))
            .cloned()
            .flatten()
            .as_deref(),
        Some("Fern Labs")
    );
}

#[tokio::test]
async fn apply_stops_at_a_failed_batch() {
    let writer = FakeWriter {
        stored: StdMutex::new(HashMap::new()),
        fail_batch: Some(2),
        batches: StdMutex::new(0),
    };
    let changes = vec![
        planned(1, "Welcome to Acme", "Acme"),
        planned(2, "Home | Bolt", "Bolt"),
        planned(3, "Ember – Lamps", "Ember"),
    ];

    let (summary, ended) = apply(&writer, &changes, 1).await;

    assert_eq!(ended, Ended::Failed);
    assert_eq!(summary.batches, 1);
    assert!(!summary.complete);
}
