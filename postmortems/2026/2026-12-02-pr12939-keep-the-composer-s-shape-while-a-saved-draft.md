---
pr: 12939
title: "fix(email): keep the composer's shape while a saved draft loads"
date: 2026-12-02
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/components/draft-load-states.tsx"
  - "apps/web/src/features/email-compose/primitives/draft-load-retry.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer-focus.ts"
  - "apps/web/src/features/email-compose/primitives/reply-composer.ts"
  - "apps/web/src/features/email-compose/primitives/reply-retried-load-focus.test.ts"
  - "apps/web/src/features/email-compose/tests/reply.ts"
  - "apps/web/src/features/email-compose/views/email-compose.test.tsx"
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
  - "apps/web/src/features/email-compose/views/reply-input-close.test.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.test.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/tests/email-e2e/harness/states-send1.ts"
  - "apps/web/tests/email-e2e/harness/ways-faults.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/send.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/states-send1-load.spec.ts"
  - "apps/web/tests/email-e2e/ways-faults-drafts.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): keep the composer's shape while a saved draft loads

[#12939](https://github.com/macro-inc/macro/pull/12939), merged 2026-12-02.

## Symptom

A saved mail draft or reply showed a bare loading line before the composer appeared,
causing its layout to jump. A failed load also needed clearer recovery.

## Root cause

Draft loading and failure used separate placeholder content rather than preserving the
composer frame and its focus path.

## Fix

`apps/web/src/features/email-compose/components/draft-load-states.tsx` supplies a
composer-shaped skeleton and retry banner. `primitives/draft-load-retry.ts` and
`reply-composer-focus.ts` keep focus through retry and hand it back to the editor when
it loads.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-compose/primitives/reply-retried-load-focus.test.ts` covers
retry focus. `apps/web/tests/email-e2e/states-send1-load.spec.ts` and
`ways-faults-drafts.spec.ts` cover loading and failure states.

## Prior art

None found.
