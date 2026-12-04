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
source: backfilled
---

# fix(email): restore saved-view reordering on touch

[#11315](https://github.com/macro-inc/macro/pull/11315), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

After Mail's touch layout moved saved views into the sidebar sheet, the
sheet enabled the mouse drag used by the desktop sidebar. Drag mode
suppresses the row menu's Move items, leaving phones and tablets without
a way to reorder saved views.

Six Chromium touch cases ran 16 times each with no retries, using the
same test files, services, and fleet database. With the bundle from main
(`616f3d087b1`), all 96 runs failed at the expected assertion. Move up
was missing in 64 runs and Move down was missing in 32. With the PR bundle
(`84e6958a209`), 91 passed. Three Chromium failures and two Redis lease
errors interrupted the initial batch. Each affected case passed on a
one-worker replay, for 96 completed passes. The action cases checked
both menu moves and order persistence after reload.

## Fix

- Use the shell's navigation sheet layout to select the existing Move up
  and Move down actions. Desktop sidebar rows still reorder by dragging.
- Enable the phone regression tests and exercise both moves at tablet
  width. Verify the visible and stored order and reopen the sheet after
  a reload to check persistence.
- Replace the known-bug waiver with proof entries for the reorder action
  and row menus. Update the Mail walkthrough and saved-view design guide.

Created with GPT-6.2 Sol in Codex.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tests/email-e2e/ledger/manifest/saved-views.ts`
- `apps/web/tests/email-e2e/ledger/proofs.tsv`
- `apps/web/tests/email-e2e/ledger/waivers.tsv`
- `apps/web/tests/email-e2e/states-saved-views-phone.spec.ts`
- `apps/web/tests/email-e2e/ways-saved-views-phone.spec.ts`

## Prior art

_not recorded_
