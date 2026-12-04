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
source: enriched
---

# fix(email): refresh Mail lists after sender filter changes

[#11314](https://github.com/macro-inc/macro/pull/11314), merged 2026-11-18.

## Symptom

Moving a sender to Signal could leave its thread in the open Noise list until reload.

## Root cause

The REST mutation reclassified the thread but the browser invalidated only REST list data. Mail tabs were reading GraphQL list queries.

## Fix

Sender-filter writes refresh enabled GraphQL email lists so the existing tab reflects the changed classification. The refresh runs after the successful rule write.

## How it was found

The E2E stale-row assertion failed 89 times in 96 base-bundle runs and passed in all 96 candidate runs.

## Prevention

`apps/web/tests/email-e2e/organise-sender.spec.ts` checks removal from the Noise list.

## Prior art

None found.
