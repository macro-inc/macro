---
pr: 11889
title: "fix(email-compose): keep added recipients when their name is typed again"
date: 2026-11-23
area: "email-compose"
crates:
  - "web"
paths:
  - ".agents/rules/web/solid.md"
  - "apps/web/src/features/email-compose/browser-test/playwright.app.config.ts"
  - "apps/web/src/features/email-compose/browser-test/recipient-already-added.app.e2e.ts"
  - "apps/web/src/features/email-compose/browser-test/recipient-hotkeys-fixture.tsx"
  - "apps/web/src/features/email-compose/components/compose-recipient-input.tsx"
  - "apps/web/src/features/email-compose/views/reply-envelope.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
  - "apps/web/src/lib/core/component/RecipientSourceControls.tsx"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: backfilled
---

# fix(email-compose): keep added recipients when their name is typed again

[#11889](https://github.com/macro-inc/macro/pull/11889), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

In an email composer, typing the name of someone already in To, Cc or Bcc and
pressing Enter or Tab could remove that person instead of adding the one typed.
In a reply, typing "ann" highlighted the thread's sender, who was already in To,
so Enter removed them.

Task: https://macro.com/app/task/01a1fb0b-f6f8-7b47-be99-1b352176de6f

Two causes:

- `RecipientSelector` lists people already selected among its suggestions, and
  Kobalte's multi-select combobox removes a selected row when it is picked again.
- Kobalte's listbox opens with its first *selected* row highlighted whenever the
  selection isn't empty (`tryAutoFocus`, meant to restore a single choice). The
  sender matched "ann" as a subsequence of the thread's scoped name, so their row
  was listed, and the highlight started on it.

## Fix

`RecipientSelector` takes a new prop, `markAlreadyAdded`, off by default. With it:

- a row for someone already in the field stays listed, dimmed with Kobalte's
  check, and is disabled, so a click, tap, Enter or Tab on it does nothing, and
  Kobalte's keyboard navigation and hover skip it;
- the highlight starts on the first row that can be picked. Kobalte opens a
  list on its first selected row, now always disabled, so the list's
  autofocus is off while someone is already added; when the user's edit or a
  plain arrow key would make Kobalte open a closed list, the selector opens it
  first; and when a page of results lands, the first row that isn't disabled
  is highlighted (`RecipientSourceControls`);
- chips still come off with their X and Backspace, because Kobalte's
  `toggleSelection` removes a selected key even when it is disabled.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/browser-test/playwright.app.config.ts`
- `apps/web/src/features/email-compose/browser-test/recipient-already-added.app.e2e.ts`
- `apps/web/src/features/email-compose/browser-test/recipient-hotkeys-fixture.tsx`

## Prior art

_not recorded_
