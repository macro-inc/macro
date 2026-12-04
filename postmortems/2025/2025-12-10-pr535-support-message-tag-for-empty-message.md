---
pr: 535
title: "fix: support message tag for empty message"
date: 2025-12-10
area: "repo"
crates: []
paths:
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
severity: user-facing
source: backfilled
---

# fix: support message tag for empty message

[#535](https://github.com/macro-inc/macro/pull/535), merged 2025-12-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

if the message content was "\n" it would be truthy but if it was "" it would be falsy. however both of these are still messages. a teammate will work on adding some sort of *sent attachment* text to make it clearer what's going on

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
