---
pr: 1342
title: "fix[mobile]: md touch handling improvements"
date: 2026-02-04
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-canvas/component/nodes/EntityMention.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/LinkWithPreview.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/Snapshot.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/links/linksPlugin.ts"
  - "js/app/packages/core/mobile/isTouchDevice.ts"
  - "js/app/packages/core/mobile/mobileWidth.ts"
severity: user-facing
source: enriched
---

# fix[mobile]: md touch handling improvements

[#1342](https://github.com/macro-inc/macro/pull/1342), merged 2026-02-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Remove touch handlers that canceled default events and manually opened items in `EntityMention.tsx`, `DocumentMention.tsx`, and `Snapshot.tsx`. Skip hover previews on touch devices in `LinkWithPreview.tsx` and `linksPlugin.ts`, and cache the result of `isTouchDevice`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
