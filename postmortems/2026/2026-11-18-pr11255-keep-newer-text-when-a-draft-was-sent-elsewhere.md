---
pr: 11255
title: "fix(email): keep newer text when a draft was sent elsewhere"
date: 2026-11-18
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/browser-test/draft-recovery.browser.e2e.ts"
  - "apps/web/src/features/email-compose/primitives/compose-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-identity.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-identity.ts"
  - "apps/web/src/features/email-compose/primitives/draft-persistence.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-persistence.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-session.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/lib/queries/email/draft-sync.scenarios.test.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-server.ts"
  - "apps/web/src/lib/queries/email/tests/draft-sync-world.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/send.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ledger/waivers.tsv"
  - "apps/web/tests/email-e2e/states-send2-kept.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): keep newer text when a draft was sent elsewhere

[#11255](https://github.com/macro-inc/macro/pull/11255), merged 2026-11-18.

## Symptom

A composer could silently lose newer text after the same draft was sent on another device or by its schedule.

## Root cause

A `DRAFT_ALREADY_SENT` response reset the composer and advanced its identity, clearing the editor and suppressing notice. The queued copy could also hide a lifecycle read reporting the send.

## Fix

Latch the refusal and settle it through `createAlreadySentSettlement` in `draft-persistence.ts`. Compare with the sent copy and keep unsent edits as a new draft, with a notice and guards against stale settlement.

## How it was found

Browser regression runs reproduced the missing notice and post-send text loss on the previous code.

## Prevention

Add settlement and identity cases in `draft-session-scenarios.test.ts`, `draft-persistence.test.ts` and `lib/queries/email/draft-sync.scenarios.test.ts`.

## Prior art

None found.
