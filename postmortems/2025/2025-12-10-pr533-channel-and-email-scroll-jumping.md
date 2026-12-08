---
pr: 533
title: "Fix: Channel and email scroll jumping"
date: 2025-12-10
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/Channel.tsx"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
  - "js/app/packages/block-channel/constants.ts"
  - "js/app/packages/block-channel/state/link.ts"
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/block-email/constants.ts"
severity: user-facing
source: enriched
---

# Fix: Channel and email scroll jumping

[#533](https://github.com/macro-inc/macro/pull/533), merged 2025-12-10.

## Symptom

Channel and email views could jump while scrolling. Opening a link to a channel message did not initially target the message.

## Root cause

The channel's target signal started empty even when URL parameters specified a message, and its virtual list waited for a size observation before mounting. In `Email.tsx`, the old handler scrolled before applying focus styling that changed the message size.

## Fix

In `Channel.tsx` the target signal initializes from the channel-specific URL parameters, and `getUrlToMessage` writes the same keys. `MessageList.tsx` mounts the virtual list as soon as it has messages and supplies a base item size. `Email.tsx` defers the scroll to a microtask after applying focus.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
