---
pr: 101
title: "fix: channel and email double send"
date: 2025-11-13
area: "repo"
crates: []
paths:
  - "js/app/packages/app/index.css"
  - "js/app/packages/block-channel/component/BaseInput.tsx"
  - "js/app/packages/block-channel/component/ChannelInput.tsx"
  - "js/app/packages/block-channel/signal/channel.ts"
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/block-email/component/EmailInput.tsx"
  - "js/app/packages/block-email/component/MessageContainer.tsx"
  - "js/app/packages/block-email/component/MessageList.tsx"
  - "js/app/packages/block-email/util/prepareEmailBody.ts"
severity: user-facing
source: backfilled
---

# fix: channel and email double send

[#101](https://github.com/macro-inc/macro/pull/101), merged 2025-11-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixed channel and email double send issue.

For channels, on send, we clear the input, allowing you to continue to type, but block you from sending another message until the post message call resolves. If it fails, we replace current input with previous input and provide a failure toast.

For email, you are simply blocked from interacting with the input box until the post message call resolves.

Additionally: 
- Fixed email draft occasionally persisting after sending a message.
- Fixed some email styling bugs. 
- Fixed email "scroll to just sent message" behavior
- Email draft inputs now get removed when the draft is deleted

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
