---
pr: 810
title: "fix: remove all tailwind colors"
date: 2026-01-07
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/CustomCursorTest.tsx"
  - "js/app/packages/app/index.css"
  - "js/app/packages/block-md/component/CollabStatus.tsx"
  - "js/app/packages/block-pdf/component/PDFPopup.tsx"
  - "js/app/packages/block-pdf/component/block.css"
  - "js/app/packages/block-pdf/component/placeables/FreeCommentPlaceable.tsx"
  - "js/app/packages/core/collab/comments/MessageTopRow.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/find-and-replace/searchHighlight.tsx"
  - "js/app/packages/core/component/ScrollContainer.tsx"
  - "js/app/packages/core/component/Toast/Toast.tsx"
  - "js/app/packages/core/component/TopBar/Badge.tsx"
  - "js/app/packages/macro-entity/src/components/Entity.tsx"
  - "js/app/packages/notifications/components/Playground.tsx"
severity: user-facing
source: enriched
---

# fix: remove all tailwind colors

[#810](https://github.com/macro-inc/macro/pull/810), merged 2026-01-07.

## Symptom

_not recorded_

## Root cause

Styles across the web app depended on hardcoded Tailwind palette classes.

## Fix

The web styles replace those palette classes, including with explicit OKLCH values in `CollabStatus.tsx` and `CustomCursorTest.tsx`. `app/index.css` removes the `floating-transparent-*` utility.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
