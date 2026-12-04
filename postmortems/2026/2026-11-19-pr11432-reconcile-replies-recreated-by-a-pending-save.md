---
pr: 11432
title: "fix(email): reconcile replies recreated by a pending save"
date: 2026-11-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/primitives/draft-session-scenarios.test.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/tests/reply.ts"
  - "apps/web/src/features/email-compose/views/reply-input.test.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/states-send2-kept.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): reconcile replies recreated by a pending save

[#11432](https://github.com/macro-inc/macro/pull/11432), merged 2026-11-19.

## Symptom

A save arriving after a reply draft was discarded could silently reopen it under a new ID and retain an attachment from the deleted draft.

## Root cause

The reply composer adopted the replacement ID without comparing it to the initial committed draft or reconciling draft-bound attachment state.

## Fix

Pass `initialSavedDraftId` into `reply-composer.ts` and detect a replacement on save. Keep the newer text, reconcile the old draft's attached state, and show the replacement notice.

## How it was found

The held-save regression reproduced the missing notice in 96 baseline runs.

## Prevention

`draft-session-scenarios.test.ts` and `reply-input.test.tsx` cover replacement recovery and normal first-save adoption.

## Prior art

None found.
