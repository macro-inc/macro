---
pr: 10409
title: "fix(xtask): reuse a running lgtm collector instead of recreating it"
date: 2026-11-12
area: "xtask"
crates: []
paths:
  - "docs/development/running-locally.md"
  - "tooling/xtask/crates/xtask_local/src/local.rs"
  - "tooling/xtask/crates/xtask_local/src/local/test.rs"
severity: internal
source: backfilled
---

# fix(xtask): reuse a running lgtm collector instead of recreating it

[#10409](https://github.com/macro-inc/macro/pull/10409), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Every `just run_local` (including `--detach`) ran `docker compose up -d lgtm` against the shared global collector `macro-lgtm-1`. Its compose config hash differs per worktree (the Tempo config bind mount is a worktree path), so Compose recreated the container, dropping the `otel-collector` network aliases and attachments other running stacks had added. Their traces stopped flowing.

## Fix

- `ensure_tracing_backend` (`tooling/xtask/crates/xtask_local/src/local.rs`): when port 4318 is open and held by our global collector (compose project `macro` and the wanted service, by label), skip `up` entirely and note that it is reusing the running collector.
- A different container on the OTLP port is still replaced, but ownership is now decided by compose labels (`collector_action`), not a `-<service>-` name substring, which matched an instance named `lgtm` too. This replaces `evict_other_collector`.
- `start_global_compose_service` passes `--no-recreate`, so a stopped collector (or headless Chrome) is only started, never replaced.
- `connect_tracing_network` only runs `docker network connect`, which does not recreate the collector; the instance `up`/`--force-recreate` calls use the instance project, not `macro`, so none of them touch it.
- Unit tests for the reuse/replace/start decision; `docs/development/running-locally.md` notes the reuse and how to pick up a changed compose definition (`docker rm -f macro-lgtm-1`).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
