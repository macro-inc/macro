---
pr: 11549
title: "fix(macrod): give harness lookups deadlines and save the panel's logs"
date: 2026-11-20
area: "macrod"
crates:
  - "coding_agent_worker"
  - "docs"
paths:
  - ".gitignore"
  - "apps/docs/AI/bring-your-own.mdx"
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/src/daemon.rs"
  - "crates/coding_agent_worker/src/daemon/test.rs"
  - "crates/coding_agent_worker/src/log_file.rs"
  - "crates/coding_agent_worker/src/main.rs"
  - "crates/coding_agent_worker/src/outbound/agent_session.rs"
  - "crates/coding_agent_worker/src/outbound/agent_session/test.rs"
  - "crates/coding_agent_worker/src/outbound/stream.rs"
  - "crates/coding_agent_worker/src/outbound/stream/test.rs"
  - "crates/coding_agent_worker/src/tui/logging.rs"
  - "crates/coding_agent_worker/src/tui/logging/test.rs"
  - "crates/coding_agent_worker/src/tui/runner.rs"
  - "crates/coding_agent_worker/src/tui/ui/pages/logs.rs"
  - "crates/coding_agent_worker/src/update/install.rs"
  - "crates/coding_agent_worker/src/update/log.rs"
  - "crates/coding_agent_worker/src/update/log/test.rs"
severity: user-facing
source: enriched
---

# fix(macrod): give harness lookups deadlines and save the panel's logs

[#11549](https://github.com/macro-inc/macro/pull/11549), merged 2026-11-20.

## Symptom

A stalled harness lookup or command could stop trigger processing until restart. Logs immediately before a worker exit could also be lost.

## Root cause

The worker awaited lookups and session calls without deadlines, and control panel logs lived only in a 500-line memory buffer.

## Fix

`outbound/stream.rs` bounds lookups and response headers, and `outbound/agent_session.rs` bounds session calls. `daemon.rs` retains a working stream on transient refresh failures. The panel persists and rotates its log beside the configuration.

## How it was found

_not recorded_

## Prevention

`crates/coding_agent_worker/src/outbound/stream/test.rs`, `outbound/agent_session/test.rs`, `daemon/test.rs`, and `tui/logging/test.rs` cover timeouts, refresh behavior, and logging.

## Prior art

None found.
