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
source: backfilled
---

# fix[channels]: message shift at small widths

[#1499](https://github.com/macro-inc/macro/pull/1499), merged 2026-02-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

I ended up separating out the margins from `macro-message-width` into `macro-message-padding` and `macro-message-margin`. This is a little hacky but allows correct spacing in styling contexts where we were relying on other padding/margins on that element. 

Additionally found that in tailwind `sm:` and `@sm:` have different breakpoints. `@sm:` is 384 px, if you're trying to find a container-query equivalent for `sm:` you want `@min-[40rem]:`. Corrected that across the code-base.

Also fixed the issues with timestamp hover.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
