---
pr: 1440
title: "fix: chat attachment mentions losing focus"
date: 2026-02-10
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/input/Attachment.tsx"
severity: user-facing
source: enriched
---

# fix: chat attachment mentions losing focus

[#1440](https://github.com/macro-inc/macro/pull/1440), merged 2026-02-10.

## Symptom

Adding a mention as a chat attachment could make the input lose focus.

## Root cause

The attachment in `core/component/AI/component/input/Attachment.tsx` could suspend while loading preview data, with no Suspense boundary at the item level.

## Fix

Wrap each `ChatAttachment` in `Suspense` inside `AttachmentList`. Rework the attachment preview lookup and use `itemToBlockName` for its entity.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
