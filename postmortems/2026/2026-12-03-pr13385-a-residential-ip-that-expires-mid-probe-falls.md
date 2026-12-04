---
pr: 13385
title: "fix(macro-box): a residential IP that expires mid-probe falls back as expired"
date: 2026-12-03
area: "macro-box"
crates: []
paths:
  - "nix/macro-box/files/agent-browser-net"
severity: user-facing
source: backfilled
---

# fix(macro-box): a residential IP that expires mid-probe falls back as expired

[#13385](https://github.com/macro-inc/macro/pull/13385), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

When a residential IP's provider validity ran out while the browser network was probing after a renewal, the watchdog stopped gost at the deadline. The probe-failure branch then saw no forwarder running and reported `forwarderExited` (the forwarder exited) instead of `expired`. The macro-box VM test's step "a residential IP whose provider validity runs out falls back to direct on time" failed this way whenever the timing lined up.

## Fix

That probe-failure branch in `agent-browser-net` now checks the expiry mark first, as the start-up probe and the main loop already do. An IP the watchdog stopped at its deadline falls back as `unreachable` / `expired`. A forwarder that really exited is still reported as `forwarderExited`.

The macro-box VM test is running on small-pickle at this commit; the result will follow in a comment.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
