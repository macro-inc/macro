---
pr: 12786
title: "fix(email): stop a sent email leaving a draft behind"
date: 2026-12-01
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/durable-send-sync.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/lib/queries/email/draft-sync.scenarios.test.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-world.ts"
severity: user-facing
source: backfilled
---

# fix(email): stop a sent email leaving a draft behind

[#12786](https://github.com/macro-inc/macro/pull/12786), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

A sent email sometimes left a draft behind: a draft holding the sent text, in a thread of its own, listed in Drafts. Opening it showed the sent text as an editable draft.

It happens when Send is pressed while the composer's autosave is behind. The composer saves drafts one after another, so a save can wait for the one before it. On a slow device, or when the local cache is busy, that wait can last seconds. Send doesn't wait for those saves, and when it succeeds the composer resets for the next email. The save still waiting then runs against the reset composer. It finds no draft to update, so it mints a new draft and thread and saves the sent text there.

The server can't tell that save from a real new draft, so it keeps it. Discarding a draft, and the other ways a composer leaves its draft, already drop saves still waiting; a successful send did not. Both the new-email composer and the inline reply composer had the gap.

Reproduced on a local stack: pausing the cache engine while the composer saved, then sending, left exactly that draft (new thread, no provider id) once the engine resumed. With this change the same run leaves none.

## Fix

```
edit ─► save A ─► (A waits before the draft queue)
edit ─► save B ─► (B waits behind A in the composer's save chain)
Send ─► send accepted ─► composer resets
                                     ├─ before: B runs, finds no draft, mints a new one with the sent text
                                     └─ now:    B is from the old identity and is dropped; A, a save of the
                                                sent draft, is dropped by the draft queue as before
```

Each composer stamps every save with its current identity version and drops a save from an older one. On a successful send, both composers now move to a new identity version before they reset, as discarding already does. The new-email composer also cancels its pending autosave.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/durable-send-sync.test.ts`
- `apps/web/src/lib/queries/email/draft-sync.scenarios.test.ts`
- `apps/web/src/lib/queries/email/tests/draft-sync-world.ts`

## Prior art

_not recorded_
