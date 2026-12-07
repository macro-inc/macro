---
pr: 10490
title: "fix(agent-harness): cap the sessions a runtime's dial restores at once"
date: 2026-11-16
area: "agent-harness"
crates:
  - "agent_harness"
paths:
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/reattach.rs"
  - "crates/agent_harness/src/domain/service/test/reattach.rs"
  - "crates/agent_harness/src/testing/helpers/agent.rs"
  - "docs/runbooks/agent-harness-runtimes.md"
severity: user-facing
source: enriched
---

# fix(agent-harness): cap the sessions a runtime's dial restores at once

[#10490](https://github.com/macro-inc/macro/pull/10490), merged 2026-11-16.

## Symptom

Reconnecting a runtime could eagerly restore hundreds of recent sessions.

## Root cause

`dial_reattach` limited simultaneous restores but did not bound the total number selected during a dial.

## Fix

Classify sessions before restoring them, always restore required sessions, and fill the remaining 50-session budget with the newest recent sessions. Leave other sessions to attach on demand.

## How it was found

_not recorded_

## Prevention

Updated dial cap coverage in `agent_harness/src/domain/service/test/reattach.rs`.

## Prior art

- [#10224](https://github.com/macro-inc/macro/pull/10224): Applied concurrency and backoff to runtime reattachment.
