---
pr: 10760
title: "fix(calendar): attribute runtime starvation and trace worker rounds"
date: 2026-11-13
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_service"
  - "macro_tower_layers"
paths:
  - ".agents/rules/observability.md"
  - "Cargo.lock"
  - "crates/calendar_events/src/domain/mutations/replacement.rs"
  - "crates/calendar_events/src/domain/outlook.rs"
  - "crates/macro_tower_layers/Cargo.toml"
  - "crates/macro_tower_layers/src/lib.rs"
  - "crates/macro_tower_layers/src/test.rs"
  - "crates/macro_tower_layers/src/thread_cpu.rs"
  - "crates/macro_tower_layers/src/thread_cpu/test.rs"
  - "docs/runbooks/agent-harness-runtimes.md"
  - "services/calendar_service/AGENTS.md"
  - "services/calendar_service/Cargo.toml"
  - "services/calendar_service/src/calendar_outbox.rs"
  - "services/calendar_service/src/calendar_outbox/test.rs"
severity: user-facing
source: enriched
---

# fix(calendar): attribute runtime starvation and trace worker rounds

[#10760](https://github.com/macro-inc/macro/pull/10760), merged 2026-11-13.

## Symptom

Calendar service logged thousands of runtime starvation warnings per day without distinguishing CPU throttling from work blocking a runtime thread.

## Root cause

The watchdog reported late ticks alone, and Fargate enforced a shared task CPU quota. The repeated fixed delays were consistent with throttling.

## Fix

Add attribution to the runtime watchdog using thread CPU and scheduling data. Use one trace span per background worker round to expose completed work cycles.

## How it was found

Production and development logs, task metrics, and spans showed warning delays clustered by task and watchdog phase.

## Prevention

Update `crates/macro_tower_layers/src/test.rs`, `thread_cpu/test.rs`, and `services/calendar_service/src/calendar_outbox/test.rs`.

## Prior art

None found.
