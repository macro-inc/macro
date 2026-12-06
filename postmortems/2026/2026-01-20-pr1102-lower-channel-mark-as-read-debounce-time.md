---
pr: 1102
title: "fix: lower channel mark as read debounce time"
date: 2026-01-20
area: "repo"
crates: []
paths:
  - "js/app/packages/block-channel/component/Channel.tsx"
severity: user-facing
source: enriched
---

# fix: lower channel mark as read debounce time

[#1102](https://github.com/macro-inc/macro/pull/1102), merged 2026-01-20.

## Symptom

A channel took longer than intended to be marked as read.

## Root cause

`Channel` in `js/app/packages/block-channel/component/Channel.tsx` relied on the read tracking component's default debounce.

## Fix

`Channel` passes `debounceTime={500}` to that component. This shortens the wait before it marks the channel as read.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
