---
pr: 5878
title: "fix(cloud): apply the bridge-forwarding watcher to the bake stack up"
date: 2026-08-24
area: "cloud"
crates: []
paths:
  - ".cursor/install.sh"
severity: user-facing
source: enriched
---

# fix(cloud): apply the bridge-forwarding watcher to the bake stack up

[#5878](https://github.com/macro-inc/macro/pull/5878), merged 2026-08-24.

## Symptom

Recurring environment builds failed waiting for the identity service to finish kickstart. It kept returning the maintenance-mode redirect.

## Root cause

`.cursor/install.sh` brought up Compose without the runtime bridge watcher. Networks created after the initial forwarding pass had no accept rules, leaving the identity service unable to reach Postgres.

## Fix

The bake wraps stack startup with `run_with_bridge_forwarding` and reapplies the rules afterward. This covers networks created during startup.

## How it was found

Six consecutive environment build logs showed the kickstart wait failing.

## Prevention

No new regression test added.

## Prior art

- [#5863](https://github.com/macro-inc/macro/pull/5863): added the forwarding watcher and strict readiness check to the runtime path.
