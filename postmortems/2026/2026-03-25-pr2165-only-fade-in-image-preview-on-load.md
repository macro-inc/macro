---
pr: 2165
title: "fix(style): only fade in image preview on load"
date: 2026-03-25
area: "style"
crates: []
paths:
  - "js/app/packages/core/component/DocumentPreview.tsx"
severity: user-facing
source: enriched
---

# fix(style): only fade in image preview on load

[#2165](https://github.com/macro-inc/macro/pull/2165), merged 2026-03-25.

## Symptom

Image previews could animate from transparent even when the image query was already ready at mount.

## Root cause

The image element in `ImageCoverStrip` always had an initial opacity of zero and always attached a load handler to fade it in.

## Fix

Capture the query's loading state at mount in `DocumentPreview.tsx` without reading its data. Apply the opacity transition and load handler only when the query initially showed a loading state.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
