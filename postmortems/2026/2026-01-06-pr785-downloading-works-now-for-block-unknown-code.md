---
pr: 785
title: "fix: downloading works now for block unknown/code"
date: 2026-01-06
area: "repo"
crates: []
paths:
  - "js/app/packages/block-canvas/component/TopBar.tsx"
  - "js/app/packages/block-code/component/TopBar.tsx"
  - "js/app/packages/block-image/component/TopBar.tsx"
  - "js/app/packages/block-pdf/component/TopBar.tsx"
  - "js/app/packages/block-unknown/component/Block.tsx"
  - "js/app/packages/block-unknown/component/TopBar.tsx"
  - "js/app/packages/block-video/component/TopBar.tsx"
  - "js/app/packages/core/util/currentBlockDocumentName.ts"
  - "js/app/packages/filesystem/src/download.ts"
  - "js/app/packages/service-clients/service-storage/client.ts"
  - "js/app/packages/service-clients/service-storage/util/filename.ts"
severity: user-facing
source: enriched
---

# fix: downloading works now for block unknown/code

[#785](https://github.com/macro-inc/macro/pull/785), merged 2026-01-06.

## Symptom

Downloads from unknown-file and code blocks failed or produced an incorrect filename.

## Root cause

The code and unknown-file blocks passed the display name directly to `downloadFile`. Naming logic varied between block types.

## Fix

Add `useBlockDocumentDownloadName` in `currentBlockDocumentName.ts` and use it from the code and unknown-file download handlers. Apply the same naming helper to handlers such as the canvas, image, and video top bars.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
