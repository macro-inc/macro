---
pr: 9331
title: "fix(properties): open a focused pill's editor on Enter"
date: 2026-11-02
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/ui/components/HoverCard.tsx"
  - "apps/web/src/features/block-md/component/Notebook.tsx"
  - "apps/web/src/features/block-md/util/createEnterOwningControl.test.ts"
  - "apps/web/src/features/block-md/util/createEnterOwningControl.ts"
  - "apps/web/src/features/block-md/util/createKeyboardFocusedControl.ts"
  - "apps/web/src/features/property/browser-test/enter.browser.e2e.ts"
  - "apps/web/src/features/property/browser-test/enter.html"
  - "apps/web/src/features/property/browser-test/enter.tsx"
  - "apps/web/src/features/property/browser-test/playwright.config.ts"
  - "apps/web/src/features/property/extractors/PropertyTooltip.test.tsx"
  - "apps/web/src/features/property/extractors/PropertyTooltip.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(properties): open a focused pill's editor on Enter

[#9331](https://github.com/macro-inc/macro/pull/9331), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Enter on a focused property pill moved focus into the document, so the next keystrokes landed in the body. Two separate causes produced this, on the title row and the side panel alike, for every property type:

- **Focus handed back after a mouse dismissal.** Closing a picker with the mouse returns focus to its pill. The document's Enter hotkey only yielded to a control that matched `:focus-visible` when focus arrived, and handed-back focus never does, even though nobody pressed that control. Space worked here, because it never goes through that hotkey.
- **A tab stop that looks like the value.** The hover card's trigger is a `div` with `role="link"` and `tabindex="0"` around each pill, so every value had two stops. The first opens the card and looks focused, but it is not a control, so Enter moved on to the document and Space did nothing.

## Fix

A control now owns Enter unless a press focused it, which is what `:focus-visible` was standing in for. It compares against the pressed node, because a press focuses the nearest focusable ancestor of what it hit. A pointer-is-down flag would not work: menus close on `pointerdown` and hand focus back before the press ends, so a real click would land inside that window.

A press only clears ownership when it lands on the control. A press that moves focus is handled by the `focusin` that follows, and one that moves none, such as dragging a scrollbar, leaves ownership alone.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/util/createEnterOwningControl.test.ts`
- `apps/web/src/features/property/browser-test/enter.browser.e2e.ts`
- `apps/web/src/features/property/browser-test/enter.html`
- `apps/web/src/features/property/browser-test/enter.tsx`
- `apps/web/src/features/property/browser-test/playwright.config.ts`
- `apps/web/src/features/property/extractors/PropertyTooltip.test.tsx`

## Prior art

_not recorded_
