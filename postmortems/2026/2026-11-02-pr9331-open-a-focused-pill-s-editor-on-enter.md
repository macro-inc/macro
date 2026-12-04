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
source: enriched
---

# fix(properties): open a focused pill's editor on Enter

[#9331](https://github.com/macro-inc/macro/pull/9331), merged 2026-11-02.

## Symptom

Enter on a focused property pill could move focus into the document instead of opening the editor.

## Root cause

The document hotkey depended on `:focus-visible`, which missed focus returned by mouse dismissal. The hover-card wrapper also added a redundant tab stop around editable pills.

## Fix

The document uses `createEnterOwningControl` to track whether a focused control owns Enter. `PropertyTooltip.tsx` removes the outer wrapper from the tab order for editable properties.

## How it was found

_not recorded_

## Prevention

`createEnterOwningControl.test.ts` checks focus and pointer ownership, and `PropertyTooltip.test.tsx` covers tab-stop behavior.

## Prior art

None found.
