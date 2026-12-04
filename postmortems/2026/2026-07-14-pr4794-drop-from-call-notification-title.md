---
pr: 4794
title: "fix(channel): drop # from call notification title"
date: 2026-07-14
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/CallStartedNotifier.tsx"
severity: user-facing
source: enriched
---

# fix(channel): drop # from call notification title

[#4794](https://github.com/macro-inc/macro/pull/4794), merged 2026-07-14.

## Symptom

Incoming call desktop notifications showed a `#` before the channel name.

## Root cause

`emitCallStartedNotification` prefixed each named channel with `#` in the title template.

## Fix

Remove the prefix in `CallStartedNotifier.tsx`. The notification title now uses the channel name directly.

## How it was found

A teammate reported that the prefix hurt readability.

## Prevention

No new regression test added.

## Prior art

None found.
