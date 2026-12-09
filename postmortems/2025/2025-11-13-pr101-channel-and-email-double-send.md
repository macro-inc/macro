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
source: enriched
---

# fix: channel and email double send

[#101](https://github.com/macro-inc/macro/pull/101), merged 2025-11-13.

## Symptom

A send could post duplicate messages from the channel and email composers. An email draft could also remain visible after sending.

## Root cause

The channel and email `BaseInput.tsx` send paths did not guard every send while the request was pending. The email path imposed a two-second timeout on the client wait.

## Fix

Guard both composers with pending-send state and await the email send without the client timeout. The channel clears its editor immediately, restores the submitted contents on rejection and propagates failures from `sendMessage`. Email clears the draft input after success, and `Email.tsx` scrolls once the new message arrives.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#69](https://github.com/macro-inc/macro/pull/69): Earlier fix for duplicate sends from the email composer.
