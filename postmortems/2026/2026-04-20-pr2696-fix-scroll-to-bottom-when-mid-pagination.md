---
pr: 2696
title: "fix(channel): fix scroll to bottom when mid pagination"
date: 2026-04-20
area: "channel"
crates: []
paths:
  - "js/app/packages/channel/Channel/Channel.tsx"
  - "js/app/packages/channel/Channel/ScrollToBottomOverlay.tsx"
  - "js/app/packages/channel/Channel/create-target-message-controller.ts"
severity: user-facing
source: enriched
---

# fix(channel): fix scroll to bottom when mid pagination

[#2696](https://github.com/macro-inc/macro/pull/2696), merged 2026-04-20.

## Symptom

Scroll to Bottom failed to reach the latest channel messages when the loaded window had more pages on both sides.

## Root cause

`ScrollToBottomOverlay` directly scrolled the existing list. Around a target message, that list could end before the channel's latest messages.

## Fix

`Channel.tsx` clears the target-message state and resets the default messages query when the current window has a previous page. Otherwise, the callback scrolls the list to its end. `ScrollToBottomOverlay` delegates to that callback.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
