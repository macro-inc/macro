---
pr: 8503
title: "fix(tasks): preserve pending creation drafts across restarts"
date: 2026-10-27
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-md/component/ComposeTask.tsx"
  - "apps/web/src/features/block-md/component/RecoverTaskDrafts.tsx"
  - "apps/web/src/features/block-md/util/taskComposerDraftSchema.ts"
  - "apps/web/src/features/block-md/util/taskComposerProperties.test.ts"
  - "apps/web/src/features/block-md/util/taskComposerProperties.ts"
  - "apps/web/src/features/block-md/util/taskComposerStorage.test.ts"
  - "apps/web/src/features/block-md/util/taskComposerStorage.ts"
  - "apps/web/src/features/block-md/util/taskComposerSubmissions.test.ts"
  - "apps/web/src/features/block-md/util/taskComposerSubmissions.ts"
  - "apps/web/src/features/crm/record-tasks-adapter.test.tsx"
  - "apps/web/src/features/crm/record-tasks-adapter.tsx"
  - "apps/web/src/lib/core/auth/clear-composer-storage.test.ts"
  - "apps/web/src/lib/core/auth/clear-composer-storage.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(tasks): preserve pending creation drafts across restarts

[#8503](https://github.com/macro-inc/macro/pull/8503), merged 2026-10-27.

## Symptom

Pending task text could disappear if the native app exited before creation finished. A late failure could also replace newer composer input.

## Root cause

The composer cleared input before the request completed and had no durable, submission-specific recovery copy.

## Fix

Task submission persists a scoped snapshot before sending and keeps it until that creation is confirmed. `RecoverTaskDrafts.tsx` offers explicit recovery and the storage isolates pending submissions from new editing state.

## How it was found

_not recorded_

## Prevention

`taskComposerStorage.test.ts`, `taskComposerSubmissions.test.ts`, and `taskComposerProperties.test.ts` cover recovery state, submission lifecycle, and saved properties.

## Prior art

- [#5717](https://github.com/macro-inc/macro/pull/5717): Changed the task composer to backend-first optimistic creation.
