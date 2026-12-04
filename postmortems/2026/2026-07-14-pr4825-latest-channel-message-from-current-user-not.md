---
pr: 4825
title: "fix(inbox): latest channel message from current user not shown after sending message"
date: 2026-07-14
area: "inbox"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/channel/message.ts"
severity: user-facing
source: backfilled
---

# fix(inbox): latest channel message from current user not shown after sending message

[#4825](https://github.com/macro-inc/macro/pull/4825), merged 2026-07-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Added invalidating and refetching the soup entity item for that channel on send

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
