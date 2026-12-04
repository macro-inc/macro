---
pr: 7530
title: "fix(xtask): recreate reloaded services so they pick up the regenerated env"
date: 2026-10-05
area: "xtask"
crates: []
paths:
  - "tooling/xtask/crates/xtask_local/src/local.rs"
severity: internal
source: backfilled
---

# fix(xtask): recreate reloaded services so they pick up the regenerated env

[#7530](https://github.com/macro-inc/macro/pull/7530), merged 2026-10-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`stack update` and the run_local `r` hotkey rewrite local.generated.env,
then reloaded changed services with `docker restart`, which keeps the env
the container was created with. A build that needs a newly mandatory var
(AI_USAGE_* after #7508) crash-looped even though the env file had it.
Reload with `compose up --force-recreate --no-deps --timeout 0` instead,
like remount already does.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
