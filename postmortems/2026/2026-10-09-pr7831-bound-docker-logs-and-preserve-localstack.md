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
source: backfilled
---

# fix(local): bound Docker logs and preserve LocalStack

[#7831](https://github.com/macro-inc/macro/pull/7831), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Starting shared tracing or Chrome with `--remove-orphans` can remove the default stack's generated LocalStack service because it is absent from the base Compose file. Workers then repeatedly fail to reach LocalStack, and unlimited Docker console logs can consume hundreds of GiB.

- Limit base and generated service logs to three 20 MB files per container.
- Preserve other containers in the shared `macro` project when starting tracing or Chrome.
- Document log rotation and cover generated logging settings for default and named instances in both local and dev modes.

These changes affect local Compose configuration and the local stack launcher. Logging limits apply to newly created containers; existing containers need recreation to adopt them. Each container retains roughly 60 MB of console logs, so older logs rotate out. Shared-service startup preserves other containers in the default project.

Validation: `cargo test -p xtask_local` passed inside Nix with `SQLX_OFFLINE` unset (122 tests). `cargo fmt --check`, `git diff --check`, and `just check` passed. The final diff contains no changes to shared backend crates, service binaries, or Cargo dependencies.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
