---
pr: 11106
title: "fix(email): end a cut desktop preview in an ellipsis"
date: 2026-11-17
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-view/browser-test/focus-rows.browser.e2e.ts"
  - "apps/web/src/features/entity/composed/list-entity/email.tsx"
severity: user-facing
source: backfilled
---

# fix(email): end a cut desktop preview in an ellipsis

[#11106](https://github.com/macro-inc/macro/pull/11106), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

On desktop email lists, a row's preview snippet that doesn't fit is cut off
mid-word with no ellipsis ("…with enough preview text to r", sometimes a lone
"H" before the reason pill). The snippet box has `truncate`, but it was also
`inline-flex`, and `text-overflow: ellipsis` never applies to a flex
container's text, so the browser just clips it. The stacked (narrow) rows
already ellipsize.

The video shows the same desktop email list rows on `main`, then with the fix,
held at 1200, 1050 and 900px wide with a 1.8x zoom on four preview ends:
before, each ends mid-word; after, each ends in "…".



[Full-quality MP4](https://github.com/macro-inc/macro/blob/pr-assets/11106/email-preview-ellipsis.mp4)

## Fix

- `features/entity/composed/list-entity/email.tsx`: the wide row's snippet box
  drops `inline-flex items-center`, so it is a plain block that draws the
  ellipsis. It is a flex item of the row, which still centers it; search hit
  highlights are inline spans and lay out the same.
- `features/email-view/browser-test/focus-rows.browser.e2e.ts`: every preview
  a row cuts short must be clipped by a box that draws an ellipsis, at every
  width the suite covers. It fails on `main` at the wide, one-line and tablet
  widths and passes with the fix.
- `apps/web/AGENTS.md`: the Focus rows suite description lists the new check.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/browser-test/focus-rows.browser.e2e.ts`

## Prior art

_not recorded_
