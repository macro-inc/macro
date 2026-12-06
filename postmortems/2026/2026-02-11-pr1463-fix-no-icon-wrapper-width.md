---
pr: 1463
title: "fix(preview): fix no icon wrapper width"
date: 2026-02-11
area: "preview"
crates: []
paths:
  - "js/app/packages/block-channel/component/Attachment.tsx"
  - "js/app/packages/core/component/ItemPreview.tsx"
severity: user-facing
source: enriched
---

# fix(preview): fix no icon wrapper width

[#1463](https://github.com/macro-inc/macro/pull/1463), merged 2026-02-11.

## Symptom

An inline preview's icon slot did not reserve a consistent width when no icon rendered.

## Root cause

`DEFAULT_ICON_CLASS` in `js/app/packages/core/component/ItemPreview.tsx` specified a height without a width.

## Fix

The icon wrapper sets both dimensions and `InlineItemPreview` renders the icon at fill size. `Attachment.tsx` also applies the close icon's dimensions with `size-3`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
