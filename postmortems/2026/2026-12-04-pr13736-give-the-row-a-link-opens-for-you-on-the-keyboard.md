---
pr: 13736
title: "fix(suggestions): give the row a link opens For you on the keyboard"
date: 2026-12-04
area: "suggestions"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/suggestions/views/for-you-view.tsx"
  - "apps/web/src/features/suggestions/browser-test/fixture.tsx"
  - "apps/web/src/features/suggestions/browser-test/for-you.browser.e2e.ts"
  - "apps/web/src/features/suggestions/AGENTS.md"
  - "docs/agent-guide/home.md"
severity: user-facing
source: written
---

# fix(suggestions): give the row a link opens For you on the keyboard

[#13736](https://github.com/macro-inc/macro/pull/13736), opened 2026-12-04.

## Symptom

After **Drafted by Macro** brought up For you on a suggestion, the arrow keys
did nothing: For you showed the suggestion and was the active split, but its
list didn't scroll until the person clicked or tabbed into it.

## Root cause

The open hands the keyboard to the split (`focusShownPane`), and the split
focus tracker focuses the split's container when nothing inside it was focused
before. For you only scrolled the linked row into view; nothing inside the
list took focus, so key presses landed on the container, which scrolls
nothing.

## Fix

For you focuses the linked suggestion's row button once its split is active
and the row is shown, unless the person put focus inside the split meanwhile.
The tracker leaves focus that is already inside a split alone, so the row
keeps it.

## How it was found

The dev end-to-end check of #13600, pressing the arrow keys after the open.

## Prevention

For you's browser tests: a link while the keyboard is in another split
focuses the row and ArrowUp scrolls the list; so does a link while the split
container holds focus and the feed loads after; a link into an inactive split
focuses the row once the split becomes active; focus the person put in For
you's sidebar, or in a field outside every split, stays.

## Prior art

- [#13600](https://github.com/macro-inc/macro/pull/13600) postmortems/2026/2026-12-04-pr13600-give-an-open-for-you-the-keyboard-from-drafted.md: gave the For you split the keyboard; this hands it on to the linked row.
- Pattern: a split that takes the keyboard by claim gets it on its container unless its content focuses what the open was for.
