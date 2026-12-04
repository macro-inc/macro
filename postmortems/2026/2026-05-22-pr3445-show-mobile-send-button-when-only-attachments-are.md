---
pr: 3445
title: "fix: show mobile send button when only attachments are present"
date: 2026-05-22
area: "repo"
crates: []
paths:
  - "js/app/packages/channel/Input/SendAction.tsx"
severity: user-facing
source: enriched
---

# fix: show mobile send button when only attachments are present

[#3445](https://github.com/macro-inc/macro/pull/3445), merged 2026-05-22.

## Symptom

The mobile channel send button stayed hidden when the composer contained only an attachment.

## Root cause

`SendAction` used a separate text-only check for mobile visibility even though sendability already included attachments.

## Fix

Use `isBlockedByEmptyInput()` for the mobile visibility rule in `channel/Input/SendAction.tsx`. This shares the composer sendability check and shows the button for attachment-only input.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2103](https://github.com/macro-inc/macro/pull/2103): addressed empty-input validation in the channel send action.
