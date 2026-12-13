//! What a run decides, apart from I/O: which re-resolved names count as a
//! change and of what kind, which stored names are cleared, the masked shapes
//! a report may show, and the paced loops over the ports the outbound adapters
//! implement.

#[cfg(test)]
mod test;

use std::{
    collections::{BTreeMap, HashSet, btree_map::Entry},
    future::Future,
    num::{NonZeroU16, NonZeroU32, NonZeroUsize},
    pin::pin,
    time::Duration,
};

use crm_core::company_metadata_resolver::{CompanyMetadataResolver, DomainResolution};
use futures::{StreamExt as _, stream};
use rand::{Rng, SeedableRng as _, rngs::StdRng};
use rootcause::{Report, bail};
use serde::{Deserialize, Serialize};
use tokio::{
    sync::Mutex,
    time::{Interval, MissedTickBehavior},
};
use uuid::Uuid;

/// Words a masked old name keeps when the new name doesn't use them: the
/// boilerplate the new rules cut, and HTML reference names, so a shape shows
/// what was cut ("Welcome to Xx" to "Xx") without naming anyone.
const UNMASKED_WORDS: &[&str] = &[
    "welcome", "to", "home", "homepage", "official", "site", "website", "page", "of", "the", "amp",
    "nbsp", "quot", "apos", "lt", "gt",
];

/// Characters that separate a name from the text a title adds around it.
const SEPARATORS: &[char] = &['|', '-', '–', '—', ':', '·', '•', ',', '/', '»', '«', '~'];

/// Leading text the new rules drop without a separator.
const LEADING_BOILERPLATE: &[&str] = &[
    "welcome to",
    "home",
    "homepage",
    "official site of",
    "official website of",
    "the official site of",
    "the official website of",
];

/// A resolved directory name that a company with no custom name shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoredName {
    pub(crate) directory_id: Uuid,
    pub(crate) domain: String,
    pub(crate) name: String,
}

/// How a re-resolved name differs from the stored one.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, strum::IntoStaticStr,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub(crate) enum ChangeKind {
    /// Only HTML character references differ ("R&amp;D" to "R&D").
    HtmlCodesOnly,
    /// Only letter case or spacing differs.
    CaseOrSpacing,
    /// Boilerplate or text before a separator was dropped from the front
    /// ("Welcome to Name", "Home - Name").
    LeadingTextCut,
    /// Text after a separator was dropped from the end ("Name – tagline",
    /// "Name | Home").
    TrailingTextCut,
    /// Anything else: the new name is not the old one with a whole part cut
    /// at a separator. Review these one by one.
    Other,
    /// Not a change kind: the row of a clear, which today's rules refuse and
    /// the site gave no other name for. `--execute` clears it and the company
    /// shows its domain. Cleared rows are counted apart from the kinds.
    Cleared,
}

/// What re-resolving one stored name found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// The site could not be fetched or read; the stored name, which today's
    /// rules accept, stays.
    FetchFailed,
    /// The site resolved but gave no usable name under the new rules; the
    /// stored name, which today's rules accept, stays.
    NoName,
    /// Today's rules refuse the stored name, and the site gave no usable name
    /// or, when `fetch_failed`, could not be fetched: the name is cleared.
    Cleared { fetch_failed: bool },
    /// The new rules pick the stored name.
    Unchanged,
    /// The new rules pick another name.
    Changed { name: String, kind: ChangeKind },
}

/// One row of a plan file: the name a dry run found, or `None` to clear the
/// stored one, which `--execute` stores only while the directory row still
/// holds `old_name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct PlannedChange {
    pub(crate) directory_id: Uuid,
    pub(crate) domain: String,
    pub(crate) old_name: String,
    pub(crate) new_name: Option<String>,
    pub(crate) kind: ChangeKind,
}

/// A planned change as a report may show it: shapes only, no names. `new` is
/// `None` for a cleared name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct MaskedChange {
    pub(crate) old: String,
    pub(crate) new: Option<String>,
    pub(crate) kind: ChangeKind,
}

/// Today's rules for what can be a company's name.
pub(crate) trait NameRules: Send + Sync {
    /// Whether the rules refuse `name` as the company name of `domain`.
    fn refuses(&self, domain: &str, name: &str) -> bool;
}

/// Reads keyset pages of stored names, in directory id order.
pub(crate) trait NamePages: Send + Sync {
    /// Up to `limit` stored names with a directory id after `after`, or from
    /// the first when `after` is `None`.
    fn page(
        &self,
        after: Option<Uuid>,
        limit: u16,
    ) -> impl Future<Output = Result<Vec<StoredName>, Report>> + Send;
}

/// Where a dry run records the changes it found.
pub(crate) trait PlanSink {
    /// Holds a change of the current page until [`PlanSink::page_done`].
    fn record(&mut self, change: &PlannedChange) -> Result<(), Report>;

    /// Saves the current page's changes, so the plan only ever holds whole
    /// pages.
    fn page_done(&mut self) -> Result<(), Report>;
}

/// How many rows of a batch a write renamed and cleared.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BatchWrites {
    pub(crate) renamed: u64,
    pub(crate) cleared: u64,
}

/// Stores planned names.
pub(crate) trait NameWriter: Send + Sync {
    /// Stores each change whose directory row still holds its domain and old
    /// name, in one transaction, and returns how many it renamed and cleared.
    fn apply(
        &self,
        changes: &[PlannedChange],
    ) -> impl Future<Output = Result<BatchWrites, Report>> + Send;
}

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ended {
    Success,
    Failed,
    /// The operator stopped it; the page in flight was dropped.
    Interrupted,
}

pub(crate) struct DryRunOptions {
    pub(crate) after: Option<Uuid>,
    pub(crate) batch_size: u16,
    pub(crate) max_batches: Option<NonZeroU32>,
    pub(crate) concurrency: NonZeroUsize,
    pub(crate) per_second: NonZeroU16,
    pub(crate) sample_size: usize,
}

/// What a dry run found, over the pages its plan saved. Only `sample` shows
/// names, and only as shapes.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DryRunSummary {
    pub(crate) batches: u32,
    pub(crate) selected: u64,
    pub(crate) fetch_failed: u64,
    pub(crate) no_name: u64,
    pub(crate) unchanged: u64,
    pub(crate) would_change: u64,
    pub(crate) would_clear: u64,
    /// The clears of sites that could not be fetched, which a later run can't
    /// rename: a cleared row is never selected again.
    pub(crate) would_clear_after_fetch_failed: u64,
    /// How each would-change row differs; cleared rows are counted apart.
    pub(crate) kinds: BTreeMap<ChangeKind, u64>,
    pub(crate) sample: Vec<MaskedChange>,
    /// Whether the run reached the last stored name.
    pub(crate) complete: bool,
    /// Pass as `--after` (with a new plan file) to resume an incomplete run.
    pub(crate) next_after: Option<Uuid>,
}

/// What applying plans did. `skipped` rows no longer held their planned
/// domain and old name: renamed since the dry run, or stored by an earlier
/// apply.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ApplySummary {
    pub(crate) planned: u64,
    pub(crate) renamed: u64,
    pub(crate) cleared: u64,
    pub(crate) skipped: u64,
    pub(crate) batches: u32,
    pub(crate) complete: bool,
}

pub(crate) fn outcome(
    stored: &StoredName,
    resolution: DomainResolution,
    rules: &impl NameRules,
) -> Outcome {
    let fetch_failed = match resolution {
        DomainResolution::Resolved(metadata) => {
            match metadata.name.filter(|name| usable_name(name)) {
                Some(name) if name == stored.name => return Outcome::Unchanged,
                Some(name) => {
                    let kind = change_kind(&stored.name, &name);
                    return Outcome::Changed { name, kind };
                }
                None => false,
            }
        }
        DomainResolution::Unavailable => true,
    };
    match (rules.refuses(&stored.domain, &stored.name), fetch_failed) {
        (true, fetch_failed) => Outcome::Cleared { fetch_failed },
        (false, true) => Outcome::FetchFailed,
        (false, false) => Outcome::NoName,
    }
}

/// A name worth storing: a letter or digit, and no control character, which
/// Postgres may refuse (NUL) or a terminal may act on.
pub(crate) fn usable_name(name: &str) -> bool {
    name.chars().any(char::is_alphanumeric) && !name.chars().any(char::is_control)
}

pub(crate) fn change_kind(old: &str, new: &str) -> ChangeKind {
    let decoded = html_escape::decode_html_entities(old);
    if decoded != old && collapse_whitespace(&decoded) == new {
        return ChangeKind::HtmlCodesOnly;
    }
    let (old, new) = (fold(&decoded), fold(new));
    if old == new {
        return ChangeKind::CaseOrSpacing;
    }
    for (index, _) in old.match_indices(new.as_str()) {
        let (before, after) = (&old[..index], &old[index + new.len()..]);
        let (before, after) = (before.trim_end(), after.trim_start());
        let cut_before = before.ends_with(SEPARATORS) || LEADING_BOILERPLATE.contains(&before);
        let cut_after = after.starts_with(SEPARATORS);
        match (before.is_empty(), after.is_empty()) {
            (true, false) if cut_after => return ChangeKind::TrailingTextCut,
            (false, true) if cut_before => return ChangeKind::LeadingTextCut,
            _ => {}
        }
    }
    ChangeKind::Other
}

fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn fold(text: &str) -> String {
    collapse_whitespace(text).to_lowercase()
}

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|ch: char| !ch.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
}

/// `text` with each word reduced to a fixed shape that hides its length:
/// `Xx` when it starts with a capital, `xx` otherwise, `9` when it starts
/// with a digit. A word of [`UNMASKED_WORDS`] stays unless `protected` holds
/// it. Spaces, separators and punctuation stay; control characters become `?`.
pub(crate) fn mask(text: &str, protected: &HashSet<String>) -> String {
    fn flush(word: &mut String, masked: &mut String, protected: &HashSet<String>) {
        let lower = word.to_lowercase();
        if let Some(first) = word.chars().next() {
            if UNMASKED_WORDS.contains(&lower.as_str()) && !protected.contains(&lower) {
                masked.push_str(word);
            } else if first.is_numeric() {
                masked.push('9');
            } else if first.is_uppercase() {
                masked.push_str("Xx");
            } else {
                masked.push_str("xx");
            }
        }
        word.clear();
    }

    let mut masked = String::with_capacity(text.len());
    let mut word = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            word.push(ch);
        } else {
            flush(&mut word, &mut masked, protected);
            masked.push(if ch.is_control() { '?' } else { ch });
        }
    }
    flush(&mut word, &mut masked, protected);
    masked
}

/// `change` as a report may show it. Every word of the new name is masked in
/// both names, so a kept word never spells part of a company's name.
pub(crate) fn masked_change(change: &PlannedChange) -> MaskedChange {
    let protected: HashSet<String> = change
        .new_name
        .as_deref()
        .map(words)
        .into_iter()
        .flatten()
        .collect();
    let all_words: HashSet<String> = UNMASKED_WORDS
        .iter()
        .map(|word| (*word).to_owned())
        .collect();
    MaskedChange {
        old: mask(&change.old_name, &protected),
        new: change
            .new_name
            .as_deref()
            .map(|new_name| mask(new_name, &all_words)),
        kind: change.kind,
    }
}

/// A uniform sample of a stream of changes, `capacity` at most.
struct Sample {
    capacity: usize,
    seen: u64,
    items: Vec<PlannedChange>,
}

impl Sample {
    fn new(capacity: usize) -> Self {
        Self {
            capacity,
            seen: 0,
            items: Vec::with_capacity(capacity),
        }
    }

    fn offer(&mut self, change: &PlannedChange, rng: &mut impl Rng) {
        self.seen += 1;
        if self.items.len() < self.capacity {
            self.items.push(change.clone());
            return;
        }
        let slot = rng.random_range(0..self.seen);
        if let Some(item) = usize::try_from(slot)
            .ok()
            .and_then(|slot| self.items.get_mut(slot))
        {
            *item = change.clone();
        }
    }

    fn masked(self) -> Vec<MaskedChange> {
        self.items.iter().map(masked_change).collect()
    }
}

/// One page's outcomes, counted into the summary only once the plan saved it.
#[derive(Default)]
struct PageTally {
    selected: u64,
    fetch_failed: u64,
    no_name: u64,
    unchanged: u64,
    clears_after_fetch_failed: u64,
    changes: Vec<PlannedChange>,
}

impl PageTally {
    fn add(&mut self, row: StoredName, outcome: Outcome) {
        self.selected += 1;
        match outcome {
            Outcome::FetchFailed => self.fetch_failed += 1,
            Outcome::NoName => self.no_name += 1,
            Outcome::Unchanged => self.unchanged += 1,
            Outcome::Cleared { fetch_failed } => {
                self.clears_after_fetch_failed += u64::from(fetch_failed);
                self.changes.push(PlannedChange {
                    directory_id: row.directory_id,
                    domain: row.domain,
                    old_name: row.name,
                    new_name: None,
                    kind: ChangeKind::Cleared,
                });
            }
            Outcome::Changed { name, kind } => self.changes.push(PlannedChange {
                directory_id: row.directory_id,
                domain: row.domain,
                old_name: row.name,
                new_name: Some(name),
                kind,
            }),
        }
    }

    fn count_into(self, summary: &mut DryRunSummary, sample: &mut Sample, rng: &mut impl Rng) {
        summary.selected += self.selected;
        summary.fetch_failed += self.fetch_failed;
        summary.no_name += self.no_name;
        summary.unchanged += self.unchanged;
        summary.would_clear_after_fetch_failed += self.clears_after_fetch_failed;
        for change in &self.changes {
            if change.new_name.is_some() {
                summary.would_change += 1;
                *summary.kinds.entry(change.kind).or_default() += 1;
            } else {
                summary.would_clear += 1;
            }
            sample.offer(change, rng);
        }
    }
}

/// Re-resolves stored names page by page and records the changes in `plan`,
/// starting at most `per_second` fetches a second, `concurrency` at a time.
/// When `interrupted` completes it drops the page in flight and stops. It
/// takes no writer: nothing it does can store a name.
pub(crate) async fn dry_run(
    pages: &impl NamePages,
    resolver: &impl CompanyMetadataResolver,
    rules: &impl NameRules,
    plan: &mut impl PlanSink,
    options: &DryRunOptions,
    interrupted: impl Future<Output = ()>,
) -> (DryRunSummary, Ended) {
    let mut interrupted = pin!(interrupted);
    let mut summary = DryRunSummary::default();
    let mut sample = Sample::new(options.sample_size);
    let mut rng = StdRng::from_os_rng();
    let pacer = Mutex::new(pacer(options.per_second));
    let mut cursor = options.after;
    let ended = loop {
        if options
            .max_batches
            .is_some_and(|max| summary.batches >= max.get())
        {
            break Ended::Success;
        }
        let page = tokio::select! {
            biased;
            () = &mut interrupted => break Ended::Interrupted,
            page = pages.page(cursor, options.batch_size) => page,
        };
        let rows = match page {
            Ok(rows) => rows,
            Err(error) => {
                tracing::error!(error = %error.format_current_context(), after = ?cursor, "page read failed");
                break Ended::Failed;
            }
        };
        let Some(last) = rows.last().map(|row| row.directory_id) else {
            summary.complete = true;
            break Ended::Success;
        };
        let full = rows.len() >= usize::from(options.batch_size);
        let fetches = stream::iter(rows)
            .map(|row| {
                let pacer = &pacer;
                async move {
                    pacer.lock().await.tick().await;
                    let resolution = resolver.resolve(&row.domain).await;
                    let outcome = outcome(&row, resolution, rules);
                    (row, outcome)
                }
            })
            .buffer_unordered(options.concurrency.get())
            .collect::<Vec<_>>();
        let resolved = tokio::select! {
            biased;
            () = &mut interrupted => break Ended::Interrupted,
            resolved = fetches => resolved,
        };

        let mut tally = PageTally::default();
        for (row, outcome) in resolved {
            tally.add(row, outcome);
        }
        let saved = tally
            .changes
            .iter()
            .try_for_each(|change| plan.record(change))
            .and_then(|()| plan.page_done());
        if let Err(error) = saved {
            tracing::error!(error = %error.format_current_context(), after = ?cursor, "plan write failed");
            break Ended::Failed;
        }
        tally.count_into(&mut summary, &mut sample, &mut rng);
        summary.batches += 1;
        cursor = Some(last);
        tracing::info!(
            batch = summary.batches,
            after = %last,
            selected = summary.selected,
            fetch_failed = summary.fetch_failed,
            no_name = summary.no_name,
            would_change = summary.would_change,
            would_clear = summary.would_clear,
            "saved page"
        );
        if !full {
            summary.complete = true;
            break Ended::Success;
        }
    };
    if !summary.complete {
        summary.next_after = cursor;
    }
    if ended == Ended::Interrupted {
        tracing::warn!(after = ?cursor, "interrupted; the page in flight was dropped");
    }
    summary.sample = sample.masked();
    (summary, ended)
}

fn pacer(per_second: NonZeroU16) -> Interval {
    let mut interval = tokio::time::interval(Duration::from_secs(1) / u32::from(per_second.get()));
    interval.set_missed_tick_behavior(MissedTickBehavior::Delay);
    interval
}

fn count(items: usize) -> u64 {
    u64::try_from(items).unwrap_or(u64::MAX)
}

/// The changes of every plan, in directory id order. A row two plans hold
/// the same way counts once; two different changes for one row are refused,
/// as is a change that stores nothing new or nothing usable, a row whose kind
/// and new name disagree, and a clear of a name `rules` accept today.
pub(crate) fn merge_plans(
    plans: impl IntoIterator<Item = PlannedChange>,
    rules: &impl NameRules,
) -> Result<Vec<PlannedChange>, Report> {
    let mut merged: BTreeMap<Uuid, PlannedChange> = BTreeMap::new();
    for change in plans {
        match change.new_name.as_deref() {
            Some(_) if change.kind == ChangeKind::Cleared => bail!(
                "plan row {} is a clear that names a new name; plans come from a dry run",
                change.directory_id
            ),
            None if change.kind != ChangeKind::Cleared => bail!(
                "plan row {} has no new name and is not a clear; plans come from a dry run",
                change.directory_id
            ),
            Some(new_name) if !usable_name(new_name) || new_name == change.old_name => bail!(
                "plan row {} stores no new usable name; plans come from a dry run",
                change.directory_id
            ),
            None if !rules.refuses(&change.domain, &change.old_name) => bail!(
                "plan row {} clears a name today's rules accept; make a new dry run",
                change.directory_id
            ),
            _ => {}
        }
        match merged.entry(change.directory_id) {
            Entry::Vacant(entry) => {
                entry.insert(change);
            }
            Entry::Occupied(entry) if *entry.get() == change => {}
            Entry::Occupied(entry) => {
                bail!("plans disagree on directory row {}", entry.key());
            }
        }
    }
    Ok(merged.into_values().collect())
}

/// Stores `changes` through `writer`, `batch_size` rows per transaction. A
/// failed batch stops the run; rerunning the same plans is safe, since a
/// stored row no longer holds its old name and is skipped.
pub(crate) async fn apply(
    writer: &impl NameWriter,
    changes: &[PlannedChange],
    batch_size: u16,
) -> (ApplySummary, Ended) {
    let mut summary = ApplySummary {
        planned: count(changes.len()),
        ..ApplySummary::default()
    };
    for batch in changes.chunks(usize::from(batch_size)) {
        match writer.apply(batch).await {
            Ok(written) => {
                summary.batches += 1;
                summary.renamed += written.renamed;
                summary.cleared += written.cleared;
                summary.skipped += count(batch.len())
                    .saturating_sub(written.renamed)
                    .saturating_sub(written.cleared);
                tracing::info!(
                    batch = summary.batches,
                    renamed = summary.renamed,
                    cleared = summary.cleared,
                    skipped = summary.skipped,
                    "applied batch"
                );
            }
            Err(error) => {
                tracing::error!(error = %error.format_current_context(), batch = summary.batches + 1, "batch failed");
                return (summary, Ended::Failed);
            }
        }
    }
    summary.complete = true;
    (summary, Ended::Success)
}
