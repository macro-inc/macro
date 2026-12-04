---
pr: 10153
title: "fix(email): send drafts whose background sync failed"
date: 2026-11-09
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/browser-test/draft-recovery-fixture.tsx"
  - "apps/web/src/features/email-compose/browser-test/draft-recovery.browser.e2e.ts"
  - "apps/web/src/features/email-compose/browser-test/ui-shim.ts"
  - "apps/web/src/features/email-compose/primitives/durable-send-sync.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/send-readiness.test.ts"
  - "apps/web/src/features/email-compose/primitives/send-readiness.ts"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
severity: user-facing
source: backfilled
---

# fix(email): send drafts whose background sync failed

[#10153](https://github.com/macro-inc/macro/pull/10153), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

Pressing Send could fail with "Failed to send email — Draft still syncing, try
again", and trying again never helped. Task:
https://macro.com/app/task/01a1c180-1fed-720b-abcb-836326a34363

In the traced case the draft was not syncing at all. Its first queued
`SaveEmailDraft` waited 30 s on a cloud-storage-service database connection
pool and came back `INTERNAL`. The mutation queue rolled it back, the working
copy was marked `failed`, and the composer latched its save policy. Send
refuses whenever that policy is latched, and the latch stays until the user
presses Retry in the sync banner.

That refusal predates the durable outbox. An outbox send carries the saved
local copy under the draft's client handles with a stable attempt id; the
server validates and admits it idempotently, creating the draft from the
snapshot if no save ever committed; and the dispatcher retries transient
failures with backoff. Offline sends already go out without any server
acknowledgement. The outbox change exempted the queued-identity checks but
left the latch check in place. Every production composer uses the outbox
(`delivery.queueActive` is always true), so the latch was the only way to
reach this toast in production.

## Fix

```
before:  Send ─▶ save local copy ─▶ latched? ──yes──▶ "Draft still syncing"
after:   Send ─▶ save local copy ─▶ outbox (attempt id, retries) ─▶ server
                                     (latch only gates legacy REST sends)
```

Send still writes the editor's current content to the working copy first and
pins that revision (`expectedLocalVersion`), so it sends what is on screen. The
existing "already queued for sending" guard and server-side attempt ids keep it
to one send. Deterministic server rejections still fail through the outbox's
own notice ("Email failed to send", with the draft recoverable).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/browser-test/draft-recovery-fixture.tsx`
- `apps/web/src/features/email-compose/browser-test/draft-recovery.browser.e2e.ts`
- `apps/web/src/features/email-compose/browser-test/ui-shim.ts`
- `apps/web/src/features/email-compose/primitives/durable-send-sync.test.ts`
- `apps/web/src/features/email-compose/primitives/send-readiness.test.ts`

## Prior art

_not recorded_
