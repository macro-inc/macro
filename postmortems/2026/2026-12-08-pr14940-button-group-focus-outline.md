---
pr: 14940
title: "fix(ui): round outer ButtonGroup segments so focus outlines are not clipped"
date: 2026-12-08
area: "ui"
crates:
  - "apps/web"
paths:
  - "apps/web/src/components/ui/components/ButtonGroup.tsx"
  - "apps/web/tests/functional/button-group-focus.spec.ts"
  - "apps/web/tests/functional/button-group-focus/fixture.tsx"
  - "apps/web/tests/functional/button-group-focus/index.html"
  - "apps/web/tests/functional/vite.config.ts"
severity: user-facing
source: written
---

# fix(ui): round outer ButtonGroup segments so focus outlines are not clipped

[#14940](https://github.com/macro-inc/macro/pull/14940).

## Symptom

When focus returned to a `ButtonGroup` segment after closing a popup or dialog with the keyboard — such as the split Project pill's caret after picking with Enter, or the top-bar Share button after sharing with Cmd+Enter — the segment showed a sharp rectangular focus outline whose outer corners were clipped by the group's rounded pill edge. Sole icon buttons in a `HeaderActionGroup` (such as Details) clipped all four corners into short grey arcs.

## Root cause

`Button` draws its keyboard focus indicator as a 2px inset outline (`focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-edge-focus`), which follows the element's `border-radius`. `ButtonGroup.Button` unconditionally overrode `rounded-full` with `rounded-none` inside an `overflow-hidden rounded-[inherit]` container, so every segment drew a square outline that got clipped at the group's curved ends. In addition, `<Button tooltip>` appends a `<span hidden>` portal marker and `<Dropdown.Content>` appends a `<div class="hidden">` marker after the trigger, while some header groups wrap segments in a layout `<div>`, so plain `:first-child`/`:last-child` selectors miss tooltipped/dropdown trailing buttons and wrapped segments.

## Fix

In `ButtonGroup.tsx`, forward only each direct non-separator, non-`InputGroup` wrapper `<div>`'s own outer-end radii (`rounded-l-[inherit]`/`rounded-r-[inherit]` horizontally, top/bottom vertically), let the first and last non-hidden segments (`:nth-child(1 of :not([hidden], .hidden))` / `:nth-last-child(1 of :not([hidden], .hidden))`) inherit those outer corners, and gate the inset outline on `keyboard:focus-visible` so focus returning from a popup's input after a mouse or touch dismiss never leaves a focus ring. Outer segments' inset focus outlines now follow the group's pill, circle, or custom radius with nothing clipped, middle segments and inner seams stay square, `InputGroup` keeps `rounded-none`, and mouse/touch closes remain outline-free.

## How it was found

User reports on the split Project property pill and top-bar Share button, reproduced in a browser on dev.

## Prevention

Added `apps/web/tests/functional/button-group-focus.spec.ts` covering split pills with dividers, wrapper divs with tooltipped segments (hidden portal markers), sole tooltipped buttons, trailing `Dropdown` triggers (`.hidden` siblings), single-segment `Tooltip` wrappers inside multi-segment groups, `InputGroup` inside `ButtonGroup`, three-segment middle buttons, custom `rounded-lg` groups, vertical groups, and mouse-click outline absence.

## Prior art

- [#12374](https://github.com/macro-inc/macro/pull/12374): added `focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-edge-focus` to `Button`, exposing `ButtonGroup.Button`'s unconditional `rounded-none`.
- [#13134](https://github.com/macro-inc/macro/pull/13134) `postmortems/2026/2026-12-02-pr13134-show-which-filter-chip-has-keyboard-focus.md`: worked around missing keyboard focus on `ButtonGroup.Button` search chips before `Button` gained its visible focus outline.
