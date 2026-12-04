---
pr: 9296
title: "fix(email-compose): stop Enter from adding a different contact than the address typed"
date: 2026-11-02
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/components/compose-recipient-input.tsx"
  - "apps/web/src/features/email-compose/views/reply-envelope.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.ranking.test.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email-compose): stop Enter from adding a different contact than the address typed

[#9296](https://github.com/macro-inc/macro/pull/9296), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Recipient suggestions are the whole contacts list, filtered in the browser. The
contacts and their display names load after the field opens, and each arrival
reorders the rows. The combobox highlights the row under the pointer on any
pointer move, and otherwise keeps the highlight on the same contact. That broke
two ways:

- With the pointer over the list, the rows reordered under it. A one-pixel
  nudge then highlighted whatever row now sat there, and Enter added that row
  instead of the typed address.
- When contacts arrived after the address was typed or pasted, the known contact
  replaced the typed row the highlight sat on. The highlight was lost and Enter
  added nothing.

The chip kept the address only in its hover card and for screen readers.

## Fix

- `RecipientSelector`: Enter on a complete address adds that address, as the
  known contact with it or else as a typed recipient. It goes through the same
  path as `addr,`. The exception is when an arrow key picked another row since
  the last edit. Tab presses Enter on an open menu, so it follows. Text that is
  not an address still stays as typed. Shift, Cmd, Ctrl or Alt with Enter, and
  IME composition, keep the old behavior. If the address is already a chip,
  Enter now clears the text instead of removing that chip.
- Email recipient chips (new email, the universal input's email draft, reply and
  forward) show the name followed by the address in muted ink. This uses a new
  `showChipAddresses` prop; other recipient pickers keep their labels. A long
  chip stays inside its row: the name, then the address, truncate, and the
  remove button stays visible.
- One test: Enter on a typed address after contacts load.
- `docs/agent-guide/email.md` describes the checks.

Hovering still highlights a row. With a complete address typed, Enter adds that
address even when the pointer highlighted another row. A click or an arrow-key
pick still adds the chosen row.

Proof: the production composer runs with the real contacts hook, and the
contacts and display-name responses are held and released at fixed keystrokes.
Runs used Chromium, Gmail and Outlook From accounts, and To, Cc and Bcc. On
main, Enter added the other contact (pointer case) or nothing (late contacts,
pasted address) in all 18 runs. With this change all 60 scenarios pass,
including mouse pick, arrows then Enter, pasted lists, `addr,` and invalid
text. The new test fails on main.

Reviewed with sol-loop: 1 round with gpt-6.1-sol on xhigh. Sol verdict: approved

Created with Claude Opus 5.5 in Claude Code.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/RecipientSelector.ranking.test.tsx`

## Prior art

_not recorded_
