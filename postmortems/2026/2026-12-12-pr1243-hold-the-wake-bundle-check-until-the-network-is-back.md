---
pr: 1243
title: "fix(desktop): hold the wake bundle check until the network is back"
date: 2026-12-12
area: "desktop"
crates: []
paths:
  - "apps/web/src/lib/tauri/bundle-update-checks.ts"
  - "apps/web/src/lib/tauri/bundle-update-checks.test.ts"
  - "postmortems/2026/2026-12-12-pr1243-hold-the-wake-bundle-check-until-the-network-is-back.md"
severity: user-facing
source: written
---

# fix(desktop): hold the wake bundle check until the network is back

[#1243](https://github.com/macro-inc/macro-internal/pull/1243).

## Symptom

Desktop web-bundle checks started on wake failed 1,518 of 2,602 times in 7
days, with a median failure after about 12 minutes (p90 about 33). An app
left open over sleep missed deploys until the next 30-minute check.

## Root cause

`tick()` started the wake check on the very tick that noticed the sleep,
often before the network was back. The native `BundleClient` used
`reqwest::Client::new()`, which has no timeouts, so a request sent then (or on
a pooled connection that died in sleep) waited for the TCP stack to give up.

## Fix

The page marks the wake and checks on a later tick, once `navigator.onLine`;
a focus on waking defers to that check, and an offline tick skips the timer
check. Timeouts on the native client, which stop a check that still hangs,
follow in a separate change because they ship only with a native release.

## How it was found

Datadog `native.bundle.check` spans grouped by trigger and outcome: wake
checks failed 58% with long durations, timer checks under 1%.

## Prevention

`bundle-update-checks.test.ts`: the wake check waits a tick and for the
network, a focus on waking defers to it, and the timer check holds while
offline. Rule CS-62 already asks for a client with a timeout; the native
follow-up applies it.

## Prior art

#13166 added the periodic, focus and wake checks; it started the wake check
on the tick that saw the sleep.
