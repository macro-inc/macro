---
pr: 14614
title: "fix(agents): draw the model selector's search as one field"
date: 2026-12-07
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/shared/model-selection-list.tsx"
  - "apps/web/src/features/agents-view/browser-test/model-selector-search.browser.e2e.ts"
severity: user-facing
source: written
---

# fix(agents): draw the model selector's search as one field

[#14614](https://github.com/macro-inc/macro/pull/14614), merged 2026-12-07.

## Symptom

On desktop, the agent and model selector's search field showed a second dark pill inside its frame. The pill sat over the typed text and clipped it.

## Root cause

`model-selection-list.tsx` rendered `<Input>` with no variant, so the field got `outline` (`bg-control not-touch:elevated`, `rounded-full`). The call site tried to cancel that with `border-0 bg-transparent shadow-none`. tailwind-merge dropped the fill and the border but kept `not-touch:elevated`, and that variant-scoped ring and shadow outranks a plain `shadow-none`. The result was a raised pill drawn inside the frame.

## Fix

The input now uses `variant="bare"`, the `Input` variant for a parent that owns the frame and the focus treatment. The override classes are gone.

## How it was found

A user report with a screenshot. The cause was found by reading the code, then confirmed with a browser check that fails on the old code (the input's computed `box-shadow` is the elevated ring stack) and passes with the fix.

## Prevention

`model-selector-search.browser.e2e.ts` (desktop) asserts that the selector's search input has no shadow and no fill. To nest an `Input` inside a styled frame, pass `variant="bare"` instead of overriding the outline variant with classes.

## Prior art

- [#13463](https://github.com/macro-inc/macro/pull/13463): changed `menu-surface` control fills inside popovers. It touched the same surfaces but was a different defect.
- [#3544](https://github.com/macro-inc/macro/pull/3544): an inline search in a menu picked up the dropdown's padding. Similar nested-search-in-menu layout fix.
