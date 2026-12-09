---
pr: 11221
title: "fix(universal-input): save and send emails under a client-minted draft handle"
date: 2026-11-18
area: "universal-input"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/universal-input/actions.test.ts"
  - "apps/web/src/features/universal-input/actions.ts"
  - "apps/web/tests/email-e2e/elsewhere.spec.ts"
  - "apps/web/tests/email-e2e/harness/journeys.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/elsewhere.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ledger/waivers.tsv"
  - "apps/web/tests/email-e2e/ways-elsewhere-create.spec.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(universal-input): save and send emails under a client-minted draft handle

[#11221](https://github.com/macro-inc/macro/pull/11221), merged 2026-11-18.

## Symptom

Save as draft and Send email in the universal input stopped with Save the draft before sending.

## Root cause

`composeDraftInput` required a server draft ID or a client-minted handle, and universal input supplied neither.

## Fix

`universal-input/actions.ts` mints and retains a draft handle for each submission and inbox. It switches to confirmed IDs after save, and a failed send retries the saved draft.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/universal-input/actions.test.ts` covers handle and retry behavior. `apps/web/tests/email-e2e/elsewhere.spec.ts` covers saving and sending from universal input.

## Prior art

None found.
