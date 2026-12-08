---
pr: 14343
title: "fix(pptx): move the caret against the text just typed"
date: 2026-12-06
area: "pptx"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/block-pptx/primitives/create-slide-editor.ts"
  - "apps/web/src/features/block-pptx/browser-test/pptx-shortcuts.browser.e2e.ts"
severity: user-facing
source: written
---

# fix(pptx): move the caret against the text just typed

[#14343](https://github.com/macro-inc/macro/pull/14343), merged 2026-12-06.

## Symptom

In the presentation editor, Ctrl+End (or another caret move) pressed right
after typing left the caret short by the characters just typed, so the next
key went inside the text: "…ReviZew" instead of "…ReviewZ".

## Root cause

Text commands run ahead of the engine: `inTurn` lets the next command start
once the previous one's synchronous part has run. `moveCaret` reads the edited
text's layout, which `refreshEditing` reloads after the engine applies the
typing, so a caret move right after typing used the layout from before it.
Waiting for the typed text (`textSettled`) would not have helped either:
`refreshEditing`, asked while another refresh was running, set a flag and
returned at once, so the typing's batch "settled" before its layout arrived.

## Fix

A call that joins a running refresh now gets that refresh's promise, which
resolves after the extra pass that covers its change; the running flag clears
in the same task as the last check, so no call joins a finished refresh.
`moveCaret` runs in turn with `settled`, waiting for the text typed before it
to be laid out while still holding the turn, so the keys after it stay in
order. Typing itself still runs ahead of the engine.

## How it was found

The post-merge full browser suite on `main` (`--repeat-each=3`) failed
"moves the caret to the end of the text with Ctrl+End" once, on desktop and
earlier on a touch tablet; the typed `Z` sat before the last character.

## Prevention

`pptx-shortcuts.browser.e2e.ts`: "Ctrl+End right after typing goes past what
was just typed" presses Home, types, presses Ctrl+End and types with no waits,
in desktop and touch-tablet modes; it failed every run before the fix.

## Prior art

- #14066 added `inTurn`: commands wait for each other's synchronous part, not
  the engine's layout; spelling underlines were gated on the text matching.
- #13945, #13982: undo and redo wait for changes still on their way, so they
  never act ahead of them; the caret now does the same.
- #14256: the chart data grid lost keys typed before its editor took focus.
