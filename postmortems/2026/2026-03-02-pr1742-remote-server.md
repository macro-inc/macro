---
pr: 1742
title: "Fix remote server"
date: 2026-03-02
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/constant/servers.ts"
severity: user-facing
source: enriched
---

# Fix remote server

[#1742](https://github.com/macro-inc/macro/pull/1742), merged 2026-03-02.

## Symptom

Remote frontend configuration sent email-service requests to localhost.

## Root cause

The email-service entry in `serverHostRemote` used a local URL.

## Fix

`core/constant/servers.ts` points the remote entry at the HTTPS email-service host for the configured dev environment.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1110](https://github.com/macro-inc/macro/pull/1110): corrected another service URL in the same server map.
