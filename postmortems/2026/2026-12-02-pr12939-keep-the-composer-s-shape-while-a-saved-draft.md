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
source: backfilled
---

# fix(email): keep the composer's shape while a saved draft loads

[#12939](https://github.com/macro-inc/macro/pull/12939), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

While a saved reply or draft is read back, Mail now keeps the composer's frame with the shared skeleton where its recipients and text appear, sized to the loaded composer so nothing jumps, instead of a bare "Loading draft…" line; the phone composers keep their header controls, send time included, so Back still works and the header keeps its width. A draft that can't be read shows "Unable to load this draft" with Retry in the look of the composer's draft banner, and after Retry the keyboard stays on the reloading draft, then returns to Retry if it fails again or moves into the composer once it can be edited. The email e2e specs, their ledger and the agent guide follow the new states.

| | Before | After |
| --- | --- | --- |
| Reply loading, dark |  |  |
| Reply loading, light |  |  |
| Reply failed, dark |  |  |
| Reply failed, light |  |  |
| Draft composer loading, light |  |  |
| Draft composer failed, dark |  |  |

| Phone | Reply loading, dark | Reply failed, light | Draft loading, dark | Draft failed, light |
| --- | --- | --- | --- | --- |
| Before |  |  |  |  |
| After |  |  |  |  |

Every state in light and dark, desktop and phone: [pr-assets/draft-load-states](https://github.com/macro-inc/macro/tree/pr-assets/draft-load-states).

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/reply-retried-load-focus.test.ts`
- `apps/web/src/features/email-compose/tests/reply.ts`
- `apps/web/src/features/email-compose/views/email-compose.test.tsx`
- `apps/web/src/features/email-compose/views/reply-input-close.test.tsx`
- `apps/web/src/features/email-compose/views/reply-input.test.tsx`
- `apps/web/tests/email-e2e/harness/states-send1.ts`
- `apps/web/tests/email-e2e/harness/ways-faults.ts`
- `apps/web/tests/email-e2e/ledger/manifest/send.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/states-send1-load.spec.ts`
- `apps/web/tests/email-e2e/ways-faults-drafts.spec.ts`

## Prior art

_not recorded_
