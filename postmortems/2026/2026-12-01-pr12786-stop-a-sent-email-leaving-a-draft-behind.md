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
source: enriched
---

# fix(email): stop a sent email leaving a draft behind

[#12786](https://github.com/macro-inc/macro/pull/12786), merged 2026-12-01.

## Symptom

A sent email could leave a separate editable draft containing the sent text.

## Root cause

A queued autosave could survive the reset after send. It found no existing draft to update and minted a new draft and thread.

## Fix

`email-composer.ts` cancels pending autosave work and advances the draft identity when a send is accepted. `reply-composer.ts` also advances the identity so queued saves cannot replay sent text against a new draft.

## How it was found

Pausing and resuming the local cache engine during compose and send reproduced the extra draft.

## Prevention

`apps/web/src/features/email-compose/primitives/durable-send-sync.test.ts` and `apps/web/src/lib/queries/email/draft-sync.scenarios.test.ts` exercise queued saves through send.

## Prior art

None found.
