---
pr: 11315
title: "fix(email): restore saved-view reordering on touch"
date: 2026-11-18
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/features/email-view/views/email-saved-views.tsx"
  - "apps/web/tests/email-e2e/ledger/manifest/saved-views.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ledger/waivers.tsv"
  - "apps/web/tests/email-e2e/states-saved-views-phone.spec.ts"
  - "apps/web/tests/email-e2e/ways-saved-views-phone.spec.ts"
  - "docs/agent-guide/email.md"
  - "docs/design/saved-views.md"
severity: user-facing
source: enriched
---

# fix(email): restore saved-view reordering on touch

[#11315](https://github.com/macro-inc/macro/pull/11315), merged 2026-11-18.

## Symptom

Phone and tablet users could no longer reorder saved mail views after the views moved
into the sidebar sheet.

## Root cause

The sheet activated desktop drag mode, which hid the Move up and Move down row actions.

## Fix

`apps/web/src/features/email-view/views/email-saved-views.tsx` selects the existing menu
moves inside the navigation sheet. Desktop sidebar rows still use drag ordering.

## How it was found

Chromium touch regression runs reproduced the missing move actions in the sheet.

## Prevention

`apps/web/tests/email-e2e/ways-saved-views-phone.spec.ts` re-enables phone coverage, and
the touch saved-view tests check the menu bounds on tablet and persisted ordering.

## Prior art

None found.
