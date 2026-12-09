---
pr: 7831
title: "fix(local): bound Docker logs and preserve LocalStack"
date: 2026-10-09
area: "local"
crates: []
paths:
  - "docker/docker-compose.yml"
  - "docs/RUNNING_LOCALLY.md"
  - "tooling/xtask/crates/xtask_local/src/local.rs"
  - "tooling/xtask/crates/xtask_local/src/local/gen_compose.rs"
  - "tooling/xtask/crates/xtask_local/src/local/gen_compose/test.rs"
severity: user-facing
source: enriched
---

# fix(local): bound Docker logs and preserve LocalStack

[#7831](https://github.com/macro-inc/macro/pull/7831), merged 2026-10-09.

## Symptom

Starting shared tracing or Chrome could remove LocalStack, leaving local workers failing repeatedly and their logs growing without limit.

## Root cause

The shared startup used Compose orphan removal with a base file that omitted the generated LocalStack service. Container console logging was uncapped.

## Fix

Preserve other project containers during shared startup. Add three-file rotation at 20 MB per file to base and generated Compose services.

## How it was found

_not recorded_

## Prevention

Add generated logging coverage in `tooling/xtask/crates/xtask_local/src/local/gen_compose/test.rs`.

## Prior art

None found.
