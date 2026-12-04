---
pr: 645
title: "fix(channel): bad block name param in channel attachments"
date: 2025-12-15
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/AttachmentsModal.tsx"
  - "js/app/packages/core/component/References.tsx"
severity: user-facing
source: enriched
---

# fix(channel): bad block name param in channel attachments

[#645](https://github.com/macro-inc/macro/pull/645), merged 2025-12-15.

## Symptom

Clicking some channel attachments passed an invalid block type to navigation.

## Root cause

The attachment click handler in `AttachmentsModal.tsx` cast `item.fileType` to `BlockName` without converting it.

## Fix

The handler resolves the attachment type through `fileTypeToBlockName`. Its navigation callback and the one in `References.tsx` accept both block names and aliases.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
