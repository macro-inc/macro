---
pr: 8803
title: "fix(email-compose): leave a deleted draft before the server settles"
date: 2026-10-30
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-thread/email-thread-operations.test.tsx"
  - "apps/web/src/features/email-thread/queries/thread-operations.ts"
  - "apps/web/src/features/email-thread/views/standalone-draft-navigation.test.tsx"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
severity: user-facing
source: enriched
---

# fix(email-compose): leave a deleted draft before the server settles

[#8803](https://github.com/macro-inc/macro/pull/8803), merged 2026-10-30.

## Symptom

Delete Draft could leave a disabled composer on screen while a save or delete was queued. The emptied thread could keep polling after returning 404.

## Root cause

`createEmailComposer` waited on save, flush, and deletion before calling `goBack`. The operations query used a constant poll interval even after `NOT_FOUND`.

## Fix

`email-composer.ts` pauses autosave and calls `goBack` before awaiting queued work. `thread-operations.ts` stops polling on `NOT_FOUND` and retains polling for other outcomes.

## How it was found

The reported scenario followed a pasted image that left a save pending.

## Prevention

`apps/web/src/features/email-compose/primitives/compose-persistence.test.ts`, `email-thread/email-thread-operations.test.tsx`, and `email-thread/views/standalone-draft-navigation.test.tsx` cover discard and polling behavior.

## Prior art

None found.
