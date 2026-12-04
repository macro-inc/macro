---
pr: 669
title: "fix: channel open jitters due to unstable location"
date: 2025-12-16
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/UnifiedListView.tsx"
  - "js/app/packages/block-channel/component/Block.tsx"
  - "js/app/packages/block-channel/component/Channel.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
  - "js/app/packages/core/block.ts"
  - "js/app/packages/macro-entity/src/queries/search.ts"
  - "js/app/packages/macro-entity/src/types/search.ts"
severity: user-facing
source: backfilled
---

# fix: channel open jitters due to unstable location

[#669](https://github.com/macro-inc/macro/pull/669), merged 2025-12-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

this is slightly better, still not perfect because it's difficult to time well with the preview image size loading + the thread layout calculation but works decently

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
