---
pr: 2227
title: "fix: channels blanking and weird virtua scroll bug"
date: 2026-03-26
area: "repo"
crates: []
paths:
  - "js/app/bun.lock"
  - "js/app/package.json"
  - "js/app/packages/block-channel/component/MessageList/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix: channels blanking and weird virtua scroll bug

[#2227](https://github.com/macro-inc/macro/pull/2227), merged 2026-03-26.

## Symptom

Channel message lists could go blank or scroll unexpectedly.

## Root cause

`MessageList` rendered the current and old channels in reverse order and used custom
index and offset calculations for scrolling in that layout.

## Fix

`js/app/package.json` updates Virtua from 0.48.1 to 0.48.8 and removes its local patch.
`js/app/packages/block-channel/component/MessageList/MessageList.tsx` uses normal
message order and native scroll alignment, and scrolls to the bottom when mounted.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#697](https://github.com/macro-inc/macro/pull/697): Also fixes Virtua list behavior and scroll restoration.
