---
pr: 10670
title: "fix(routines): background draft follow-ups"
date: 2026-11-15
area: "routines"
crates:
  - "agent_harness_service"
  - "scheduled_action"
  - "web"
paths:
  - "apps/web/src/features/routines/primitives/draft-job-dialog.test.ts"
  - "apps/web/src/features/routines/primitives/draft-job-dialog.ts"
  - "apps/web/src/features/routines/queries/draft-jobs-sync.ts"
  - "apps/web/src/features/routines/queries/draft-jobs.test.ts"
  - "apps/web/src/features/routines/queries/draft-jobs.ts"
  - "apps/web/src/features/routines/routine-background-drafts.tsx"
  - "apps/web/src/lib/queries/auth/account-scope.test.tsx"
  - "apps/web/src/lib/queries/auth/account-scope.ts"
  - "crates/scheduled_action/AGENTS.md"
  - "crates/scheduled_action/src/domain/drafts.rs"
  - "crates/scheduled_action/src/domain/drafts/jobs/test.rs"
  - "crates/scheduled_action/src/domain/drafts/test.rs"
  - "docs/agent-guide/ai-chat.md"
  - "services/agent_harness_service/src/scheduling.rs"
  - "services/agent_harness_service/src/scheduling/test.rs"
severity: user-facing
source: backfilled
---

# fix(routines): background draft follow-ups

[#10670](https://github.com/macro-inc/macro/pull/10670), merged 2026-11-15.

## Symptom

_not recorded_

## Root cause

Review of https://github.com/macro-inc/macro/pull/10576 (background routine drafts) found gaps that leave stale or missing drafts in the New routine dialog, the pill and the toasts, and two backend paths that can leave work running:

- A failed list read blanked the cached drafts (the query gated on `isSuccess`).
- A login that replaced the session kept the previous account's drafts, and a start still in flight across it listed the previous account's draft in the new account's list, or sent its retry as the new login.
- A start that answered after New routine closed was dropped: no pill, no toast.
- A draft on screen that a newer draft displaced kept its toast suppressed.
- A remote removal could be undone by a list read already under way, and a late start answer could overwrite a newer state with `drafting`.
- A background draft whose session would not stop, finished or cut off at its limit, stayed live until it was discarded or expired.
- Both draft sweeps ran in one loop, so a stalled sweep held up the other, and a sweep that overran its ticks was followed by a burst of them.

## Fix

- `useDraftJobs` gates on `isPending` (FE-48), so a failed refetch keeps the listed drafts.
- `scheduledActionKeys.draftJobs` joins `ACCOUNT_SOURCE_PREFIXES`, and `useDraftJobs` waits for `queryAccountSessionPending()` to clear, so a login that replaces the session forgets the old drafts and reads the new account's once the login is confirmed. `startDraftJob` captures the login session before it starts (`queryAccountSession`, which only a new login changes, not a failed identity read) and answers with why when a login replaced it meanwhile, before sending a retry too. `listDraftJob` writes nothing across a new login or while one waits to be confirmed, and still reads the list again after stopping a read under way.
- `createDraftJobDialog` takes a `report` callback. A start that finishes after the dialog closed hands its job to the list (`reportDraftJob`), so the pill and toasts pick it up. A start that answers with an error message after the dialog closed is still dropped: there is no job to report.
- A displaced on-screen draft that is still drafting leaves the dialog's on-screen set, so its toast shows when it finishes.
- `draft-jobs-sync` treats a remote `removed` update like a local discard, so neither a read already under way nor a start that answers late can bring the draft back. `listDraftJob` keeps a cached job that is past drafting rather than overwrite it with a late `drafting` snapshot.
- `Cleanup` (`crates/scheduled_action/src/domain/drafts.rs`) deletes a background draft's session when stopping it fails (`stop_or_delete`), both when the draft finishes and when its drafter is dropped at its limit. The row stays, so the draft stays readable. The test fake gains sessions that won't stop.
- Each draft sweep runs on its own worker (`spawn_sweep` in `services/agent_harness_service/src/scheduling.rs`), and one that overran its ticks is followed by one late sweep, then a full interval (`MissedTickBehavior::Delay`, as the suggestion sweep has).
- The scheduled_action guide and the background drafts walkthrough (`docs/agent-guide/ai-chat.md`) mention the delete above and the 7-day retention of unopened drafts.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/routines/primitives/draft-job-dialog.test.ts`
- `apps/web/src/features/routines/queries/draft-jobs.test.ts`
- `apps/web/src/lib/queries/auth/account-scope.test.tsx`

## Prior art

_not recorded_
