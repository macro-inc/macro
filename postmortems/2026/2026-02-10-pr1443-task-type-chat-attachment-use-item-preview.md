---
pr: 1443
title: "fix: task type chat attachment + use item preview directly in chat attachment"
date: 2026-02-10
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/input/Attachment.tsx"
  - "js/app/packages/core/component/ItemPreview.tsx"
severity: user-facing
source: enriched
---

# fix: task type chat attachment + use item preview directly in chat attachment

[#1443](https://github.com/macro-inc/macro/pull/1443), merged 2026-02-10.

## Symptom

_not recorded_

## Root cause

`AI/component/input/Attachment.tsx` built its own navigation target for chat attachments instead of using the task-aware preview component.

## Fix

Chat attachment rendering now uses `ItemPreview`. `ItemPreview.tsx` exposes icon customization for that use and handles the attachment's navigation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#525](https://github.com/macro-inc/macro/pull/525): Fixed task-block navigation in the same preview component.
