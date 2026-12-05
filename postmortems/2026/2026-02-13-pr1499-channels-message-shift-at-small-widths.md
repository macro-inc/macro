---
pr: 1499
title: "fix[channels]: message shift at small widths"
date: 2026-02-13
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/rightbar/Rightbar.tsx"
  - "js/app/packages/app/index.css"
  - "js/app/packages/block-channel/component/BaseInput.tsx"
  - "js/app/packages/block-channel/component/Channel.tsx"
  - "js/app/packages/block-channel/component/Compose.tsx"
  - "js/app/packages/block-channel/component/Message/MessageContainer.tsx"
  - "js/app/packages/block-channel/component/Message/ThreadReplyIndicator.tsx"
  - "js/app/packages/block-email/component/CollapsedMessage.tsx"
  - "js/app/packages/block-email/component/Compose.tsx"
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/block-email/component/MessageContainer.tsx"
  - "js/app/packages/block-email/component/MessageList.tsx"
  - "js/app/packages/core/component/AI/component/AIChatEmptyState.tsx"
  - "js/app/packages/core/component/Message.tsx"
severity: user-facing
source: enriched
---

# fix[channels]: message shift at small widths

[#1499](https://github.com/macro-inc/macro/pull/1499), merged 2026-02-13.

## Symptom

Channel messages and the composer could shift out of alignment in narrow panes.

## Root cause

`macro-message-width` bundled responsive margins with width. Some consumers also applied
their own spacing, and viewport and container breakpoints switched layouts at different
widths.

## Fix

`js/app/packages/app/index.css` separates width, margin, and padding utilities. Channel
components select the spacing appropriate to their wrapper and use a 40-rem container
breakpoint for responsive layout. The message rendering changes also address timestamp
hover.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
