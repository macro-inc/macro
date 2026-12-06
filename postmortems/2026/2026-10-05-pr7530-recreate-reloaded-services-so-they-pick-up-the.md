---
pr: 7530
title: "fix(xtask): recreate reloaded services so they pick up the regenerated env"
date: 2026-10-05
area: "xtask"
crates: []
paths:
  - "tooling/xtask/crates/xtask_local/src/local.rs"
severity: internal
source: enriched
---

# fix(xtask): recreate reloaded services so they pick up the regenerated env

[#7530](https://github.com/macro-inc/macro/pull/7530), merged 2026-10-05.

## Symptom

A reloaded local service could crash-loop because a newly required variable was missing from its process despite being present in the generated env file.

## Root cause

`reload_services` in `xtask_local/src/local.rs` used `docker restart`, which keeps the environment captured when the container was created.

## Fix

The rebuild path supplies the regenerated environment to `reload_services`. It recreates only changed services with Compose, so their containers read the current environment.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#7508](https://github.com/macro-inc/macro/pull/7508): The newly required AI usage variables exposed the stale container environment.
