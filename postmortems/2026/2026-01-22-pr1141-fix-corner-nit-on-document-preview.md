---
pr: 1141
title: "fix(md): fix corner nit on document preview"
date: 2026-01-22
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/DocumentPreview.tsx"
  - "js/app/packages/macro-icons/macro-embed.svg"
severity: user-facing
source: enriched
---

# fix(md): fix corner nit on document preview

[#1141](https://github.com/macro-inc/macro/pull/1141), merged 2026-01-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Remove the `bg-dialog` class from the popup container in `js/app/packages/core/component/DocumentPreview.tsx`. Replace the inline embed glyph with the shared `MacroEmbed` asset.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
