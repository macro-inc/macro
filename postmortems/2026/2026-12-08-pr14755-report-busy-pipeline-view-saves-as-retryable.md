---
pr: 14755
title: "fix(crm): report busy pipeline view saves as retryable"
date: 2026-12-08
area: "crm"
crates:
  - "web"
  - "docs"
  - "crm"
  - "backend_integration_tests"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/queries/pipeline-views.test.ts"
  - "apps/web/src/features/crm/queries/pipeline-views.ts"
  - "apps/web/src/features/database/core/write-failure.ts"
  - "apps/web/src/lib/service-clients/service-storage/databases.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/databases.ts"
  - "crates/databases/crm/core/src/pipelines.rs"
  - "crates/databases/crm/core/src/pipelines/activity.rs"
  - "crates/databases/crm/outbound/AGENTS.md"
  - "crates/databases/crm/outbound/src/pipelines.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipeline_workflows/http.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipelines/requirements.rs"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-08-pr14755-report-busy-pipeline-view-saves-as-retryable.md"
severity: user-facing
source: written
---

# fix(crm): report busy pipeline view saves as retryable

[#14755](https://github.com/macro-inc/macro/pull/14755).

## Symptom

A saved pipeline view's sort reverted after its save failed with an empty 500.
The person had no actionable indication that the pipeline was busy.

## Root cause

Ordinary writes acquired the pipeline lifecycle row lock with a five-second
lock timeout, but propagated PostgreSQL contention as an untyped storage error.
The HTTP boundary turned it into an empty 500. Imports already handled the
same contention as a typed retryable error. The historical lock holder remains
unknown; a held reader lock reproduces the ordinary-write failure locally.

The web transport also lost the retryable meaning of 503. Its existing generic
failure-toast callback worked in a local empty-500 probe, so the original
absence of a visible notice was not reproduced.

## Fix

Return the existing typed contention error for ordinary pipeline writes and
preserve it through the web transport. The existing view-failure toast now
explains that the view is busy and asks the person to try again, and failed
pipeline view mutations restore the last confirmed view immediately in cache
before invalidating so a timed-out refetch cannot leave an unsaved optimistic
sort on screen. Do not alter lock strength, timeout, authorization or the stored
view on rejection. Trace whether the write guard encountered contention.

## How it was found

A customer report led to a trace showing PostgreSQL lock timeout 55P03 on the
pipeline lifecycle row. A controlled local reader lock reproduced the empty
500. Code inspection compared ordinary writes with import contention handling.

## Prevention

The HTTP regression holds a real conflicting row lock, expects typed 503,
checks that the old saved sort survives, and retries successfully after release.
It fails with 500 without the fix. The transport regression fails when 503 is
classified as a generic HTTP error. The view-cache regressions confirm a failed
update or removal restores the last confirmed view even without a refetch while
preserving earlier saved edits in a queued sequence. The bounded-pool regression
confirms timed out readers and writers release their connections.

## Prior art

- #14266: surface optimistic undo failures when the asynchronous write settles.
- #8259: detached writes still need visible failure and telemetry.
- #13961: keep personal All records settings separate from shared saved views.
- #13708: failed optimistic updates must preserve later edits.
