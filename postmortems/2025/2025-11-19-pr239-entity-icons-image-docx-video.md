---
pr: 239
title: "fix: entity icons (image, docx, video)"
date: 2025-11-19
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/EntityIcon.tsx"
severity: user-facing
source: enriched
---

# fix: entity icons (image, docx, video)

[#239](https://github.com/macro-inc/macro/pull/239), merged 2025-11-19.

## Symptom

Image, DOCX, and video entities did not get their corresponding file icons.

## Root cause

The file-extension check in `js/app/packages/core/component/EntityIcon.tsx` used the set of extensions supported by the code block.

## Fix

Use `blockAcceptedFileExtensionSet` in `EntityIcon.tsx`. The icon lookup can then accept extensions handled by the broader set of app blocks.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
