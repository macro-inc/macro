---
pr: 11575
title: "fix(code-mode): let programs run four searches at once instead of one"
date: 2026-11-20
area: "code-mode"
crates:
  - "agent_code_mode"
  - "code_execution"
  - "sdk"
  - "search_service"
  - "system_skills"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/agent_code_mode/SKILL.md"
  - "crates/agent_code_mode/src/inbound/toolset/shared/program.md"
  - "crates/code_execution/AGENTS.md"
  - "crates/code_execution/src/outbound/deno/bootstrap.mjs"
  - "crates/code_execution/src/outbound/deno/test.rs"
  - "crates/search_service/src/api/search/simple.rs"
  - "crates/system_skills/src/compose_routines/instructions.md"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/src/entities/search/namespace.ts"
severity: user-facing
source: enriched
---

# fix(code-mode): let programs run four searches at once instead of one

[#11575](https://github.com/macro-inc/macro/pull/11575), merged 2026-11-20.

## Symptom

Running all searches serially could push code-mode programs past their execution deadline.

## Root cause

The prompt prescribed serial searches and the existing runtime cap did not allow the level of parallelism evaluated by the change.

## Fix

Raise the per-program bound in `deno/bootstrap.mjs` to four searches and queue later calls. Update code-mode guidance to describe bounded parallel searching.

## How it was found

The PR body compares simulated completion times using a week of recorded production search timings.

## Prevention

Update runtime concurrency coverage in `crates/code_execution/src/outbound/deno/test.rs`.

## Prior art

- [#11556](https://github.com/macro-inc/macro/pull/11556): Earlier two-search runtime cap.
- [#11548](https://github.com/macro-inc/macro/pull/11548): Earlier guidance to run searches serially.
