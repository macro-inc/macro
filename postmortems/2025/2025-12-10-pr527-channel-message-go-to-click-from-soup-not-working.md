---
pr: 527
title: "fix: channel message go to click from soup not working"
date: 2025-12-10
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/Message/MessageContainer.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix: channel message go to click from soup not working

[#527](https://github.com/macro-inc/macro/pull/527), merged 2025-12-10.

## Symptom

Using Go to from a Soup channel-message result could miss the target message. An older target could lose its highlight before it came into view.

## Root cause

The channel `MessageList` relied on the virtualizer's estimated positions for the scroll, and its highlight timer started when the target changed.

## Fix

The list uses the target message element's ref to finish scrolling with `scrollIntoView`. `MessageContainer.tsx` receives the target state from the list, which starts the highlight after the scroll.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
