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
source: backfilled
---

# fix(email-compose): leave a deleted draft before the server settles

[#8803](https://github.com/macro-inc/macro/pull/8803), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Delete on a standalone draft waited for the in-flight save, the local flush, and the server delete before it left. A queued write can wait out the mutation queue's request and delivery timeouts. After a pasted image left a save pending, the button greyed out and the composer stayed on screen.

The queued delete removes the draft from its thread optimistically. A draft-only thread then rendered an empty "[No subject]" view while the composer still waited. That view kept polling `email/threads/<id>/operations` after the server answered 404.

Depends on #8798, #8799 and #8802. This branch includes their commits until they merge.

## Fix

```text
Before
Delete -> pause autosave -> await save -> await flush -> await delete -> goBack
          (each await can take minutes; the thread empties while they run)

After
Delete -> pause autosave -> goBack
          then in the background: await save -> flush -> delete -> report a failure
```

Autosave stays paused while the draft is discarded, so disposal cannot save it again. The operations query stops polling once the last error is `NOT_FOUND`. Other errors keep the 5 second poll.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/compose-persistence.test.ts`
- `apps/web/src/features/email-thread/email-thread-operations.test.tsx`
- `apps/web/src/features/email-thread/views/standalone-draft-navigation.test.tsx`

## Prior art

_not recorded_
