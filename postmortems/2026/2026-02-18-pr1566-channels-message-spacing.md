---
pr: 1566
title: "fix[channels]: message spacing"
date: 2026-02-18
area: "unknown"
crates: []
paths:
  - "js/app/packages/block-channel/component/Message/MessageAttachments.tsx"
  - "js/app/packages/block-channel/component/Message/MessageContainer.tsx"
  - "js/app/packages/core/component/Message.tsx"
severity: user-facing
source: enriched
---

# fix[channels]: message spacing

[#1566](https://github.com/macro-inc/macro/pull/1566), merged 2026-02-18.

## Symptom

Channel messages had unwanted space beneath each row.

## Root cause

`MessageAttachments.tsx` could leave the attachment wrapper visible for a deleted message or one without displayed attachments.

## Fix

`MessageAttachments.tsx` applies `hidden` when the attachment visibility condition fails. `MessageContainer.tsx` also changes consecutive-message grouping to a ten-minute window and adjusts spacing around reply controls.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
