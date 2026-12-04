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
source: enriched
---

# fix(email): send drafts whose background sync failed

[#10153](https://github.com/macro-inc/macro/pull/10153), merged 2026-11-09.

## Symptom

Send could show Draft still syncing, try again even though retrying Send never helped.

## Root cause

A failed queued draft save latched the composer save policy. Existing send readiness treated that failed background save as a reason to block outbox admission.

## Fix

`send-readiness.ts` allows the durable outbox to admit a valid local draft after background sync fails. The send carries the saved snapshot, and `email-composer.ts` distinguishes admission failures in its error handling.

## How it was found

A trace showed the first draft save timing out at the database pool and leaving the draft failed.

## Prevention

`durable-send-sync.test.ts`, `send-readiness.test.ts`, and `draft-recovery.browser.e2e.ts` cover sending with failed background sync.

## Prior art

None found.
