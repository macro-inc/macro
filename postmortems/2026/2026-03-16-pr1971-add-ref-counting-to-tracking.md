---
pr: 1971
title: "fix: add ref counting to tracking"
date: 2026-03-16
area: "repo"
crates: []
paths:
  - "js/app/packages/service-clients/service-connection/client.ts"
severity: user-facing
source: enriched
---

# fix: add ref counting to tracking

[#1971](https://github.com/macro-inc/macro/pull/1971), merged 2026-03-16.

## Symptom

Closing one consumer of an entity stream could clear the stream while another consumer still used it.

## Root cause

In `service-connection/client.ts`, every close action called `clearStream` without checking whether the entity had other consumers.

## Fix

Count opens per entity ID and skip duplicate upstream open requests. Decrement on close and clear the stream only when its last consumer closes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
