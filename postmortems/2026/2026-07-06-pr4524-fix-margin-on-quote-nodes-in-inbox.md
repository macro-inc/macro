---
pr: 4524
title: "fix(inbox): fix margin on quote nodes in inbox"
date: 2026-07-06
area: "inbox"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/views/inbox/inbox-card-layouts.tsx"
severity: user-facing
source: enriched
---

# fix(inbox): fix margin on quote nodes in inbox

[#4524](https://github.com/macro-inc/macro/pull/4524), merged 2026-07-06.

## Symptom

Quoted text in an Inbox channel card could have incorrect margins.

## Root cause

`ChannelCardLayout` in `inbox-card-layouts.tsx` rendered the quote preview without a flex content container.

## Fix

`ChannelCardLayout` adds `flex` to the preview's `InboxCard.Content`. This changes how the quote node participates in the preview layout.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
