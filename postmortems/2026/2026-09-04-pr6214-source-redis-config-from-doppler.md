---
pr: 6214
title: "fix(agent-harness): source Redis config from Doppler"
date: 2026-09-04
area: "agent-harness"
crates: []
paths:
  - "infra/stacks/agent-harness-service/Pulumi.dev.yaml"
  - "infra/stacks/agent-harness-service/Pulumi.prod.yaml"
  - "infra/stacks/agent-harness-service/index.ts"
severity: internal
source: backfilled
---

# fix(agent-harness): source Redis config from Doppler

[#6214](https://github.com/macro-inc/macro/pull/6214), merged 2026-09-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- remove the standalone ECS `REDIS_URI` environment variable, which is ignored when `APP_SECRETS_JSON` is present
- remove the now-unused Macro cache Pulumi configuration
- rely on the agent-harness Doppler contract check now present on `main`

## How it was found

_not recorded_

## Prevention

- `cargo metadata --no-deps --format-version 1`
- `cargo test -p agent_harness_service`
- `cargo fmt --all -- --check`
- `cargo clippy -p agent_harness_service --bin agent_harness_service_doppler_config -- -D warnings`
- loaded the agent-harness `dev` and `prd` Doppler configs through the validation binary
- `bun run lint` in `infra/`
- `git diff --check`

Local `bun run check` could not execute because this isolated worktree does not have infra dependencies installed (`tsc: command not found`); CI runs the repository TypeScript check.

## Prior art

_not recorded_
