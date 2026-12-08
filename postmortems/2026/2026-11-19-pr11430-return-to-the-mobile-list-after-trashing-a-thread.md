---
pr: 11430
title: "fix(email): return to the mobile list after trashing a thread"
date: 2026-11-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/EmailBlockAdapter.test.tsx"
  - "apps/web/src/features/block-email/EmailBlockAdapter.tsx"
  - "apps/web/tests/email-e2e/ledger/manifest/organise.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/states-elsewhere-surfaces.spec.ts"
  - "apps/web/tests/email-e2e/states-organise-title.spec.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): return to the mobile list after trashing a thread

[#11430](https://github.com/macro-inc/macro/pull/11430), merged 2026-11-19.

## Symptom

On phones, deleting a thread from its title menu moved it to Trash but left it open instead of returning to Mail or Search.

## Root cause

`EmailBlockAdapter` did not provide the delete handler with the Back callback for a thread opened from its list.

## Fix

`EmailBlockAdapter.tsx` checks the list navigation source against the preceding history entry on web or the pane behind the current one on native. It passes the existing Back callback when the destination matches.

## How it was found

Repeated browser tests passed the provider Trash assertion but failed the return-to-list assertion.

## Prevention

`EmailBlockAdapter.test.tsx` covers matching and missing list sources, and the email end-to-end tests cover Mail and Search return paths.

## Prior art

None found.
