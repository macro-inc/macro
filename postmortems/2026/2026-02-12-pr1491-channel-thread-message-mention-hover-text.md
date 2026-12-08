---
pr: 1491
title: "fix: channel thread/message mention hover text"
date: 2026-02-12
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/DocumentPreview.tsx"
severity: user-facing
source: enriched
---

# fix: channel thread/message mention hover text

[#1491](https://github.com/macro-inc/macro/pull/1491), merged 2026-02-12.

## Symptom

Hovering a mention of a channel thread message lost the message-specific preview text.

## Root cause

In `core/component/DocumentPreview.tsx`, `PopupPreview` passed the channel ID and item type to `useItemPreviewData` without the message ID from the link parameters.

## Fix

Read `URL_PARAMS_CHANNEL.message` when the preview is for a channel. Pass that message ID to `useItemPreviewData` alongside the entity ID and type.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
