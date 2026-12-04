---
pr: 12311
title: "fix(routines): keep picked items inside the step card"
date: 2026-11-27
area: "routines"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/routines/browser-test/knob-overflow.browser.e2e.ts"
  - "apps/web/src/features/routines/browser-test/knobs.html"
  - "apps/web/src/features/routines/browser-test/knobs.tsx"
  - "apps/web/src/features/routines/browser-test/stubs/entities.ts"
  - "apps/web/src/features/routines/browser-test/stubs/entity-display.tsx"
  - "apps/web/src/features/routines/browser-test/stubs/quick-access.ts"
  - "apps/web/src/features/routines/browser-test/stubs/user-icon.tsx"
  - "apps/web/src/features/routines/browser-test/vite.config.ts"
  - "apps/web/src/features/routines/components/routine-knob-entity.tsx"
  - "apps/web/src/features/routines/components/routine-step-knobs.tsx"
severity: user-facing
source: backfilled
---

# fix(routines): keep picked items inside the step card

[#12311](https://github.com/macro-inc/macro/pull/12311), merged 2026-11-27.

## Symptom

_not recorded_

## Root cause

A routine step's sentence shows the items its knobs picked: channels, documents, email threads and so on. A long item, such as an email thread with a long subject, never cut short. It pushed the sentence past the step card's right edge, and the items after it ran off the card: about 290 px past it on desktop and 614 px on a phone, where the page also scrolled sideways. Under Settings, a long value folded its label onto two lines.

## Fix

A picked item was an inline flex row of an icon and a name. A flex row is never narrower than its whole name, so the sentence's paragraph, a grid item, grew to its widest item. The item is now an inline grid whose name column is `minmax(0, max-content)`: it can shrink to nothing, so the sentence keeps the card's width and wraps, and the item's max width cuts a long name with an ellipsis.

```
before  inline-flex  [icon][Alert: insight 'GraphQL soup: >25 users ... crossed its threshold]  -> past the card
after   inline-grid  [icon][Alert: insight 'GraphQL soup: >25 us...],  | card edge
                     columns auto | minmax(0, max-content), max width 100% - 1em
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/routines/browser-test/knob-overflow.browser.e2e.ts`
- `apps/web/src/features/routines/browser-test/knobs.html`
- `apps/web/src/features/routines/browser-test/knobs.tsx`
- `apps/web/src/features/routines/browser-test/stubs/entities.ts`
- `apps/web/src/features/routines/browser-test/stubs/entity-display.tsx`
- `apps/web/src/features/routines/browser-test/stubs/quick-access.ts`
- `apps/web/src/features/routines/browser-test/stubs/user-icon.tsx`
- `apps/web/src/features/routines/browser-test/vite.config.ts`

## Prior art

_not recorded_
