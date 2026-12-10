---
pr: 691
title: "fix(crm): count only Last Interaction lookups against their time budget"
date: 2026-12-10
area: "crm"
crates:
  - "crm_core"
paths:
  - "crates/databases/crm/core/Cargo.toml"
  - "crates/databases/crm/core/src/pipelines.rs"
  - "crates/databases/crm/core/src/pipelines/activity.rs"
  - "crates/databases/crm/core/src/pipelines/activity/test.rs"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr691-count-only-last-interaction-lookups-against-their-time-budget.md"
severity: user-facing
source: written
---

# fix(crm): count only Last Interaction lookups against their time budget

[#691](https://github.com/macro-inc/macro-internal/pull/691).

## Symptom

Under load on dev, a company pipeline's rows failed to load with a server error, "Pipeline activity query timed out", after about 20 s. The table then showed that its latest data could not be refreshed.

## Root cause

The rows read projects each company's Last Interaction through a viewer-authorized lookup with a 15 s request budget. The budget was a deadline set when the read began. It was therefore spent by the wait for a write in progress, the schema, view and cell reads, and the reads of any retry at a newer table version. In the failing trace, those took 19 s and no lookup had run, yet the next budget check failed the whole read.

## Fix

The budget counts only the time spent inside activity lookups (Last Interaction values and Company or Contact sort ranks). An overrun still fails the read, as #14730 decided, so a sort or filter by Last Interaction never returns a partly ordered page.

## How it was found

A dev check of held pipeline reads under concurrent writers (#639) hit the error. Its trace showed the activity span with zero batches and the time in the storage reads.

## Prevention

A paused-clock unit test spends 20 s before the first lookup and 20 s between lookups. It checks that a 10 s lookup still fits, and that a second one is cut off when the 5 s left run out. On the old deadline, the first lookup fails.

## Prior art

- #14730 (`postmortems/2026/2026-12-08-pr14730-sort-company-pipelines-by-last-interaction.md`) added the activity projection and its budget, and chose to fail on overrun rather than return a partially sorted or filtered page; that stays.
- #278 (`postmortems/2026/2026-12-09-pr278-sort-pipeline-records-alphabetically-by-display-name.md`) put the name-sort ranks under the same budget; they now spend it only while they run.
- #639 and #660 stopped pipeline reads from holding the pipeline lock through slow work; their retries share one activity request, and those retries no longer spend its budget.
