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
source: backfilled
---

# fix(tasks): preserve pending creation drafts across restarts

[#8503](https://github.com/macro-inc/macro/pull/8503), merged 2026-10-27.

## Symptom

_not recorded_

## Root cause

Creating a task clears the composer while the request is still pending. If connectivity stalls and iOS terminates the app, the only remaining copy is lost with the process. A late failure can also overwrite newer input.

Addresses [MACRO-3949](https://macro.com/app/tasks/01a16060-309f-7ef2-b7e0-869c00973eb5).

## Fix

Persist each submission separately before sending it. Keep an account- and context-scoped recovery copy until creation is confirmed. Reopening the composer exposes unconfirmed drafts, including after a native restart. Recovery is explicit because the create endpoint has no idempotency key and a lost response could hide a successful creation.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/util/taskComposerProperties.test.ts`
- `apps/web/src/features/block-md/util/taskComposerStorage.test.ts`
- `apps/web/src/features/block-md/util/taskComposerSubmissions.test.ts`
- `apps/web/src/features/crm/record-tasks-adapter.test.tsx`
- `apps/web/src/lib/core/auth/clear-composer-storage.test.ts`

## Prior art

_not recorded_
