---
pr: 8612
title: "fix(channels): keep ringing pins joinable and size pins like iMessage"
date: 2026-10-23
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/components/ChannelPins.tsx"
  - "apps/web/src/features/channels-view/components/ChannelsMobileView.test.tsx"
  - "apps/web/src/features/channels-view/components/ChannelsMobileView.tsx"
severity: user-facing
source: enriched
---

# fix(channels): keep ringing pins joinable and size pins like iMessage

[#8612](https://github.com/macro-inc/macro/pull/8612), merged 2026-10-23.

## Symptom

Pinned mobile channels lost Join and Decline while a call rang. Feed rows and pins also had keyboard focus problems.

## Root cause

`ChannelsMobileView` removed every pinned channel from the feed, which is where the incoming call actions render. It also disabled the shared row focus behavior.

## Fix

`ChannelsMobileView.tsx` keeps pinned channels in the feed while a call is ringing and re-enables row focus. `ChannelPins.tsx` adds a visible focus indicator and revises pin sizes and alignment.

## How it was found

PR review identified the missing incoming call actions and keyboard focus behavior.

## Prevention

`ChannelsMobileView.test.tsx` checks that Join remains available for a pinned channel with an incoming call.

## Prior art

- [#8611](https://github.com/macro-inc/macro/pull/8611): The original mobile channel pin change.
