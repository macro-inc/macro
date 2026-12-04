---
pr: 9288
title: "fix(email-compose): keep chips and typed text on Enter over an invalid address"
date: 2026-11-01
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/RecipientSelector.test.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email-compose): keep chips and typed text on Enter over an invalid address

[#9288](https://github.com/macro-inc/macro/pull/9288), merged 2026-11-01.

## Symptom

_not recorded_

## Root cause

The recipient selector always listed the typed addresses already chosen among
the suggestions. When the text matched nothing else, such a chip was the first
row. Enter toggled it off (Tab presses Enter on an open menu), and the
selection change made the combobox clear its input. The same path removes a Cc
chip on Enter over invalid text.

## Fix

- `RecipientSelector` no longer appends the chosen typed addresses
  (`customUsers`) to the suggestions. They stay in the combobox's options,
  hidden from the dropdown, through the hidden-selected path that replaced this
  list. Selection, the chip's remove button and Backspace keep working. Enter
  on text that matches nothing now does nothing. Picking a real match, the
  exact typed address, `addr,` and Tab on a valid address behave as before.
- `RecipientSelector.test.tsx` adds one test for Enter over invalid text with
  a typed chip in the field.
- `docs/agent-guide/email.md` adds the check.

Proof: the production composer, driven in Chromium and Firefox with Gmail and
Outlook accounts on a stubbed backend, loses the chip and the text and saves
`to: []` on main, and keeps both and saves the chip with this change. The
neighbouring recipient flows behave the same on both. The new test fails on
main.

Reviewed with sol-loop: 1 round with gpt-6.1-sol. Sol verdict: approved

Created with Claude Opus 5.5 in Claude Code.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/RecipientSelector.test.tsx`

## Prior art

_not recorded_
