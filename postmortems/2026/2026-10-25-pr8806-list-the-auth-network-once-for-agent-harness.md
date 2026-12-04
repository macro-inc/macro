---
pr: 8806
title: "fix(local): list the auth network once for agent_harness_service"
date: 2026-10-25
area: "local"
crates: []
paths:
  - "docker/docker-compose.yml"
severity: user-facing
source: backfilled
---

# fix(local): list the auth network once for agent_harness_service

[#8806](https://github.com/macro-inc/macro/pull/8806), merged 2026-10-25.

## Symptom

_not recorded_

## Root cause

#8567 and #8638 each added `auth` to `agent_harness_service.networks` in `docker/docker-compose.yml`, leaving a duplicate map key. Strict YAML parsing rejects it, so `xtask_local`'s `slack_import_worker_is_opt_in` test fails and the Rust `test` job goes red for every PR that touches `xtask_local`.

## Fix

Keep the first `auth` entry with its comment and drop the second copy (3 lines).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
