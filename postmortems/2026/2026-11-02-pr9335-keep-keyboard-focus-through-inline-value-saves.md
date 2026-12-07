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
source: enriched
---

# fix(properties): keep keyboard focus through inline value saves

[#9335](https://github.com/macro-inc/macro/pull/9335), merged 2026-11-02.

## Symptom

Saving an inline property by keyboard could move focus to the page body. After a failed save the field could remain unfocused.

## Root cause

The inline editors disabled focused inputs during saves and did not use the root restore path when Enter or Escape removed an input.

## Fix

`useInlineEditor.ts` shares keyboard handling and restores focus through `Property.Root` if focus fell to the body. The inline editors use read-only fields during saves so a failure can leave focus in place.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/property/editors/inline/InlineEditor.test.tsx` and `apps/web/src/features/property/editors/inline/browser-test/inline-focus.browser.e2e.ts` cover keyboard focus across saves and cancellation.

## Prior art

None found.
