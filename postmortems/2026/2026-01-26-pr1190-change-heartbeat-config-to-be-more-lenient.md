---
pr: 1190
title: "fix(sync): change heartbeat config to be more lenient"
date: 2026-01-26
area: "sync"
crates: []
paths:
  - "js/app/packages/service-clients/service-sync/source.ts"
  - "js/app/packages/websocket/core/websocket-heartbeat-options.ts"
  - "js/app/packages/websocket/core/websocket.ts"
severity: user-facing
source: backfilled
---

# fix(sync): change heartbeat config to be more lenient

[#1190](https://github.com/macro-inc/macro/pull/1190), merged 2026-01-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

I'm hopefull this will fix some of the "recconecting" issues seen in markdown editing.

The heartbeat config was too aggressive, and it didn't play well with the recconection logic.

This pr does two things:
1. Bumps the hearbeat thresdholds to be more lenient
2. Config option to not auto start heartbeat. allows sync-service ws to manage starting / stopping its own heartbeat

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
