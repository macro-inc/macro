---
pr: 3430
title: "fix(md): floating scroll, update floating menu styles"
date: 2026-05-20
area: "md"
crates: []
paths:
  - "js/app/packages/block-md/component/Block.tsx"
  - "js/app/packages/block-md/component/FormatTools.tsx"
  - "js/app/packages/block-md/component/MarkdownPopup.tsx"
  - "js/app/packages/core/component/GeneralizedPopup/Popup.tsx"
severity: user-facing
source: enriched
---

# fix(md): floating scroll, update floating menu styles

[#3430](https://github.com/macro-inc/macro/pull/3430), merged 2026-05-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`Block.tsx` moves the Markdown portal scope into an inner wrapper inside `Scroll`. `FormatTools.tsx`, `MarkdownPopup.tsx`, and `GeneralizedPopup/Popup.tsx` update the floating controls and menu styling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2990](https://github.com/macro-inc/macro/pull/2990): Updated the styling and layer depth of floating menus.
