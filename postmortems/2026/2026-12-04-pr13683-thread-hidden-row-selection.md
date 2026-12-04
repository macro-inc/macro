---
pr: 13683
title: "fix(email): show the selection on a thread's hidden-messages row"
date: 2026-12-04
area: "email"
crates:
  - "apps/web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-email/browser-test/hidden-messages.browser.e2e.ts"
  - "apps/web/src/features/block-email/browser-test/hidden-messages.html"
  - "apps/web/src/features/block-email/browser-test/hidden-messages.tsx"
  - "apps/web/src/features/email-thread/primitives/thread-navigation.ts"
  - "apps/web/src/features/email-thread/views/message-list.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: written
---

# fix(email): show the selection on a thread's hidden-messages row

[#13683](https://github.com/macro-inc/macro/pull/13683), merged YYYY-MM-DD.

## Symptom

In a thread with collapsed messages, clicking the first message and pressing
Down (or `n`) moved the selection onto the "Show N hidden messages" row, which
showed no highlight, so the selection seemed to vanish until the next key.

## Root cause

The row is a deliberate keyboard stop (`shownStops` adds it; Enter there opens
the hidden messages), tracked by `hiddenChipFocused` rather than a card's
`focusedId`. `MessageList` read that flag only to darken the row's text, while a
selected card gets a wash and `data-selected`, so nothing marked the row as the
selection. Opening a reply with `r` from the row also never cleared the flag.

## Fix

While the keyboard is on the row, its band takes a selected card's wash and
carries `data-selected`; `openHotkeyTarget` leaves the row before a reply opens.
The stop itself is kept, by precedent with `n`/`p`, Enter and Escape.

## How it was found

A dev walk of the thread keys: Down from the first message, then `n`.

## Prevention

`hidden-messages.browser.e2e.ts` mounts the real thread over six messages and
asserts the row is the one selected element, with the wash, after Down or `n`,
that Enter opens the hidden messages, and that `r` leaves it unselected.

## Prior art

- [#13606](https://github.com/macro-inc/macro/pull/13606) `postmortems/2026/2026-12-04-pr13606-move-the-keyboard-off-a-clicked-message-once-its-selection-leaves.md`: the keyboard selection lives apart from DOM focus; the hidden row is the one stop that never got a selected look.
