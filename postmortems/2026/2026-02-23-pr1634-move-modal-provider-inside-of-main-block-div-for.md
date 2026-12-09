---
pr: 1634
title: "fix(blocks): move modal-provider inside of main block div for all blocks"
date: 2026-02-23
area: "blocks"
crates: []
paths:
  - "js/app/packages/block-canvas/component/Block.tsx"
  - "js/app/packages/block-chat/component/Block.tsx"
  - "js/app/packages/block-code/component/Block.tsx"
  - "js/app/packages/block-image/component/Block.tsx"
  - "js/app/packages/block-md/component/Block.tsx"
  - "js/app/packages/block-pdf/component/Block.tsx"
  - "js/app/packages/block-project/component/Block.tsx"
  - "js/app/packages/block-unknown/component/Block.tsx"
  - "js/app/packages/block-video/component/Block.tsx"
severity: user-facing
source: enriched
---

# fix(blocks): move modal-provider inside of main block div for all blocks

[#1634](https://github.com/macro-inc/macro/pull/1634), merged 2026-02-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The affected block components under `js/app/packages/` move `ModalsProvider` inside each
block's outer container. The provider and its children now sit within the block's root
element.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
