---
pr: 9335
title: "fix(properties): keep keyboard focus through inline value saves"
date: 2026-11-02
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/property/editors/hooks/useInlineEditor.ts"
  - "apps/web/src/features/property/editors/inline/InlineBooleanEditor.tsx"
  - "apps/web/src/features/property/editors/inline/InlineEditor.test.tsx"
  - "apps/web/src/features/property/editors/inline/InlineLinkEditor.tsx"
  - "apps/web/src/features/property/editors/inline/InlineNumberEditor.tsx"
  - "apps/web/src/features/property/editors/inline/InlineTextEditor.tsx"
  - "apps/web/src/features/property/editors/inline/browser-test/inline-focus.browser.e2e.ts"
  - "apps/web/src/features/property/editors/inline/browser-test/inline-focus.html"
  - "apps/web/src/features/property/editors/inline/browser-test/inline-focus.tsx"
  - "apps/web/src/features/property/editors/inline/browser-test/playwright.config.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(properties): keep keyboard focus through inline value saves

[#9335](https://github.com/macro-inc/macro/pull/9335), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Saving an inline property value left a keyboard user on the page body, so the next Tab started from the wrong place and shortcuts stopped acting on the row. Two causes combined:

- Enter and Escape remove the focused field, and nothing handed focus back. The pick editors do this through `Property.Root`; the inline editors never called it.
- Fields were `disabled` while saving. A browser takes focus off a disabled element, so focus dropped as soon as Enter started the save, not when it finished. A failed save then reopened an unfocused field that the keyboard could not reach.

## Fix

Fields go `readOnly` during a save, so they keep focus and a failure leaves the user where they were. When Enter or Escape ends the edit, focus returns through the existing `Property.Root` path, so inline values and pick editors share one restore path.

Focus only moves back if it is still on the page body. If the user tabbed or clicked somewhere else while the save ran, it stays there. Blur never restores focus, because leaving the field already chose where focus goes.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/property/editors/inline/InlineEditor.test.tsx`
- `apps/web/src/features/property/editors/inline/browser-test/inline-focus.browser.e2e.ts`
- `apps/web/src/features/property/editors/inline/browser-test/inline-focus.html`
- `apps/web/src/features/property/editors/inline/browser-test/inline-focus.tsx`
- `apps/web/src/features/property/editors/inline/browser-test/playwright.config.ts`

## Prior art

_not recorded_
