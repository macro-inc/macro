---
pr: 10315
title: "fix(macrod): show why an agent adapter install failed"
date: 2026-11-11
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/src/tui/agent_catalog/npm_adapter.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/test.rs"
  - "crates/coding_agent_worker/src/tui/quickstart/test.rs"
  - "crates/coding_agent_worker/src/tui/ui/quickstart.rs"
severity: user-facing
source: enriched
---

# fix(macrod): show why an agent adapter install failed

[#10315](https://github.com/macro-inc/macro/pull/10315), merged 2026-11-11.

## Symptom

A failed macrod adapter install could show only npm's debug-log pointer, clipped on the
Quickstart screen.

## Root cause

 `AdapterInstall` reported the last output line rather than the error reason, and
Quickstart allocated one status row.

## Fix

`crates/coding_agent_worker/src/tui/agent_catalog/npm_adapter.rs` summarizes the error
and log location and records stderr with install context. `src/tui/ui/quickstart.rs`
wraps the status across up to four rows.

## How it was found

_not recorded_

## Prevention

`crates/coding_agent_worker/src/tui/agent_catalog/test.rs` checks the npm error summary,
and `src/tui/quickstart/test.rs` checks wrapping at both terminal sizes.

## Prior art

None found.
