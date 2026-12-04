---
pr: 5878
title: "fix(cloud): apply the bridge-forwarding watcher to the bake stack up"
date: 2026-08-24
area: "cloud"
crates: []
paths:
  - ".cursor/install.sh"
severity: user-facing
source: backfilled
---

# fix(cloud): apply the bridge-forwarding watcher to the bake stack up

[#5878](https://github.com/macro-inc/macro/pull/5878), merged 2026-08-24.

## Symptom

Six consecutive recurring environment builds failed on 2026-08-24, all identically: `✗ Waiting for FusionAuth (kickstart) — Failed ~5m57s`, maintenance-mode 302 (`bld-20260824-647f21ce`, `-54d5f4fb`, `-7052de40`, `-eaae6d1a`, `-8ad45732`, `-7f4642a2`).

Root cause is the bug #5863 fixed for the runtime path but not the bake: compose creates the stack networks in the middle of `just stack up`, and a bridge born after the iptables pass has no `DOCKER-FORWARD` accept rules. FusionAuth boots unable to reach Postgres and wedges in maintenance mode. `stack.sh` wraps its bring-up in `run_with_bridge_forwarding` (re-applies rules every 3s); `install.sh` still called `just stack up --infra-only` bare.

Before #5863's strict-200 kickstart wait this failure was silent: bakes "succeeded" while snapshotting a wedged FusionAuth — the source of the "unable to lookup identity providers" symptom agents used to hit at runtime. Now it fails loudly at bake time.

## Root cause

_not recorded_

## Fix

Mirror `stack.sh`: wrap the bake's `just stack up` in `run_with_bridge_forwarding`, re-assert rules after.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
