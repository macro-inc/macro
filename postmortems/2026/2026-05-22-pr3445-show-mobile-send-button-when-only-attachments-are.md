---
pr: 3445
title: "fix: show mobile send button when only attachments are present"
date: 2026-05-22
area: "repo"
crates: []
paths:
  - "js/app/packages/channel/Input/SendAction.tsx"
severity: user-facing
source: backfilled
---

# fix: show mobile send button when only attachments are present

[#3445](https://github.com/macro-inc/macro/pull/3445), merged 2026-05-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The mobile send button was hidden whenever there was no text input, even if the user had attached an image. Use hasSendableInputContent so the button shows whenever there is text or attachments.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
