---
pr: 11418
title: "fix(email): settle a deleted draft in an open composer"
date: 2026-11-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/queries/draft-lifecycle-source.test.tsx"
  - "apps/web/src/features/email-compose/queries/draft-lifecycle.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ledger/waivers.tsv"
  - "apps/web/tests/email-e2e/states-compose-elsewhere.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): settle a deleted draft in an open composer

[#11418](https://github.com/macro-inc/macro/pull/11418), merged 2026-11-19.

## Symptom

A draft deleted in one browser could remain editable and sendable in another browser that already had it open.

## Root cause

The lifecycle query in `draft-lifecycle.ts` treated only a missing response as an unavailable draft. An unauthorized response could leave the previous editable state in place.

## Fix

In cookie-auth mode, refresh the credentials after an unauthorized response and repeat the thread read. If that response is still unauthorized, derive the unavailable lifecycle state.

## How it was found

A two-browser regression repeatedly reproduced the missing unavailable notice and active composer.

## Prevention

`draft-lifecycle-source.test.tsx` covers confirmed loss of access, and `tests/email-e2e/states-compose-elsewhere.spec.ts` exercises the two-browser deletion.

## Prior art

None found.
