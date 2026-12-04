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
source: enriched
---

# fix(routines): background draft follow-ups

[#10670](https://github.com/macro-inc/macro/pull/10670), merged 2026-11-15.

## Symptom

Background routine drafts could disappear after a failed read, appear under the wrong account, or finish without a notification after the dialog closed.

## Root cause

The queries gated display on their latest success, retained state across account changes, and depended on the dialog owner for some job reporting.

## Fix

The draft queries scope pending and cached results to the account session, keep available drafts on read failure, and synchronize removals across views. Dialog jobs report completion to the app's global pill and toast handlers.

## How it was found

Review of the background routine drafts change identified the failure paths.

## Prevention

`apps/web/src/features/routines/queries/draft-jobs.test.ts` and `primitives/draft-job-dialog.test.ts` cover list and dialog behavior, and `crates/scheduled_action/src/domain/drafts/jobs/test.rs` covers backend jobs.

## Prior art

- [#10576](https://github.com/macro-inc/macro/pull/10576): added the background draft flow reviewed here.
