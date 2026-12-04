---
pr: 11314
title: "fix(email): refresh Mail lists after sender filter changes"
date: 2026-11-18
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "apps/web/src/lib/queries/soup/graphql/mail-list-revalidation.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/organise-sender.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): refresh Mail lists after sender filter changes

[#11314](https://github.com/macro-inc/macro/pull/11314), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Sender → Signal saved the rule while the open Noise list could keep showing the thread until reload. The REST write updates thread classification in the same transaction, but the browser only invalidated REST Soup lists. The Mail tabs read through GraphQL.

The repeated browser regression failed at the stale Noise row assertion in **89/96** runs on base bundle `616f3d087b139f342f06111681aaadc4688b93ed` and passed in **96/96** runs on the candidate bundle `7308ff4f1da59433a11380c04bf125c536fb3881`. Both used services built at `616f3d087b139f342f06111681aaadc4688b93ed`. The seven other main attempts encountered six Chromium crashes and one Redis lease stall.

| Provider | Before stale row | Before pass | Before other | After pass | After stale row | After other |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Gmail | 45/48 | 0/48 | 3/48 | 48/48 | 0/48 | 0/48 |
| Outlook | 44/48 | 0/48 | 4/48 | 48/48 | 0/48 | 0/48 |

Run on the email fleet with `tools/e2e 2 <log> EMAIL_E2E_STACK_POOL=0 EMAIL_E2E_DIST=<bundle> -- --config <capture-config> organise-sender.spec.ts --grep 'takes the thread out of the Noise list' --retries 0 --repeat-each 48`. The capture config disables trace and video for the repeat batches.

## Fix

- Refresh enabled GraphQL Soup lists filtered by email importance after a sender rule is saved or removed with Undo.
- Make the browser regression check both the open Noise list and the next visit to Signal without reloading Mail. The regression runs for Gmail and Outlook.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/organise-sender.spec.ts`

## Prior art

_not recorded_
