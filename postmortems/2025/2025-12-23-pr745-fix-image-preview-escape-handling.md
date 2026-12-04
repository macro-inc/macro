---
pr: 745
title: "fix(channels): fix image preview escape handling"
date: 2025-12-23
area: "channels"
crates: []
paths:
  - "js/app/packages/core/component/ImageGalleryPreview.tsx"
  - "js/app/packages/core/component/ImagePreview.tsx"
severity: user-facing
source: enriched
---

# fix(channels): fix image preview escape handling

[#745](https://github.com/macro-inc/macro/pull/745), merged 2025-12-23.

## Symptom

Escape did not reliably dismiss the channel image preview.

## Root cause

The dialog content in `ImageGalleryPreview.tsx` and `ImagePreview.tsx` canceled autofocus on open.

## Fix

Both dialogs allow their default open autofocus so they can receive keyboard input. The gallery keeps its navigation controls mounted and hides unavailable arrows.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
