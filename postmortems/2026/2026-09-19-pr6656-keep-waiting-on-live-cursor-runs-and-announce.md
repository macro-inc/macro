---
pr: 6656
title: "fix(agents): keep waiting on live Cursor runs and announce under the right parent"
date: 2026-09-19
area: "agents"
crates:
  - "cursor_cloud_agents"
  - "lexical-service"
  - "web"
paths:
  - ".github/workflows/web-app-check-main.yml"
  - "apps/web/src/features/block-agent/component/AgentMessage.tsx"
  - "apps/web/src/features/block-agent/debug/Gallery.tsx"
  - "crates/cursor_cloud_agents/src/domain/service.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test.rs"
  - "services/lexical-service/src/endpoints/agent-announcement.test.ts"
  - "services/lexical-service/src/endpoints/agent-announcement.ts"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main.rs"
severity: user-facing
source: backfilled
---

# fix(agents): keep waiting on live Cursor runs and announce under the right parent

[#6656](https://github.com/macro-inc/macro/pull/6656), merged 2026-09-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- `cargo test -p cursor_cloud_agents`: 195 passed (two new tests: a briefly quiet stream is kept; a long silence reconnects past the failure budget).
- `bun test` + `bun run check` in `services/lexical-service`: green (check was red on main).
- `apps/web` tsc clean; vitest for `block-agent` and `MagicChip`: 308 passed.
- `just check`, `cargo fmt --check`, clippy on `cursor_cloud_agents`, `cargo x deps --check`, `cargo x kafka-topics --check`: clean.
- Not exercised in a browser: the failed-turn line is a string change on an existing component.

## Prior art

_not recorded_
