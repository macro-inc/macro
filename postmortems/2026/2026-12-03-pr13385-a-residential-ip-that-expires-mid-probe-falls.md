---
pr: 13385
title: "fix(macro-box): a residential IP that expires mid-probe falls back as expired"
date: 2026-12-03
area: "macro-box"
crates: []
paths:
  - "nix/macro-box/files/agent-browser-net"
severity: user-facing
source: enriched
---

# fix(macro-box): a residential IP that expires mid-probe falls back as expired

[#13385](https://github.com/macro-inc/macro/pull/13385), merged 2026-12-03.

## Symptom

The browser network could report that its forwarder exited when a residential IP expired during a post-renewal probe.

## Root cause

The probe-failure branch in `agent-browser-net` checked whether the forwarder was running without first reading the watchdog's expiry marker.

## Fix

Check the expiry marker first and fall back with the expired reason when it exists. Preserve the forwarder-exited reason for actual exits.

## How it was found

The existing VM test failed when the IP deadline landed during the probe.

## Prevention

No new regression test added.

## Prior art

None found.
