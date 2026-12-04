---
pr: 251
title: "fix: channel image delete"
date: 2025-11-20
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/ImagePreview.tsx"
severity: user-facing
source: enriched
---

# fix: channel image delete

[#251](https://github.com/macro-inc/macro/pull/251), merged 2025-11-20.

## Symptom

The image preview could show Delete for the current user's image without the channel attachment identifiers needed for deletion.

## Root cause

`ImagePreview.tsx` rendered Delete based on `isCurrentUser` alone, and the delete handler started with an `isDss` guard.

## Fix

`showDeleteMediaButton` requires `channelId`, `messageId`, `attachmentId`, and `isCurrentUser`. The button calls `handleDeleteChannelMedia`, which drops the `isDss` guard.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
