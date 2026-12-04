---
pr: 706
title: "fix(channel): Reply input mentions menu displaying all users"
date: 2025-12-18
area: "channel"
crates: []
paths:
  - "js/app/packages/block-channel/component/ReplyInputsPortaler.tsx"
severity: user-facing
source: enriched
---

# fix(channel): Reply input mentions menu displaying all users

[#706](https://github.com/macro-inc/macro/pull/706), merged 2025-12-18.

## Symptom

The channel thread reply composer's mentions menu showed all contacts.

## Root cause

`ReplyInputsPortaler.tsx` rendered `BaseInput` without a participant list for mention suggestions.

## Fix

`ReplyInputsPortaler` maps the channel store's participants through `channelParticipantInfo`. It passes the resulting `channelUsers` accessor to `BaseInput` so the menu uses channel participants.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
