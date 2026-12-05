---
pr: 10157
title: "fix(macrod): stop the control panel's memory from growing"
date: 2026-11-10
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "Cargo.lock"
  - "Cargo.toml"
  - "crates/coding_agent_worker/AGENTS.md"
  - "crates/coding_agent_worker/Cargo.toml"
  - "crates/coding_agent_worker/e2e/memory_soak.py"
  - "crates/coding_agent_worker/src/main.rs"
  - "crates/coding_agent_worker/src/tui/api.rs"
  - "crates/coding_agent_worker/src/tui/api/test.rs"
  - "crates/coding_agent_worker/src/tui/app.rs"
severity: user-facing
source: enriched
---

# fix(macrod): stop the control panel's memory from growing

[#10157](https://github.com/macro-inc/macro/pull/10157), merged 2026-11-10.

## Symptom

The macrod control panel's resident memory grew by roughly 2–4 MB per minute and could
reach gigabytes before restart.

## Root cause

On musl release builds, Zig's small allocation slabs could retain blocks freed on
different Tokio workers. Dashboard polling repeatedly constructed Reqwest clients and
reloaded root certificates, creating that allocation churn.

## Fix

`crates/coding_agent_worker/src/main.rs` selects mimalloc for musl builds.
`src/tui/api.rs` reuses dashboard HTTP client state, reducing certificate parsing on
each poll.

## How it was found

Resident-memory sampling showed growth while a heaptrack run of a glibc build kept a
flat live heap.

## Prevention

`crates/coding_agent_worker/e2e/memory_soak.py` detects continuing resident-memory
growth. `src/tui/api/test.rs` covers the dashboard HTTP client.

## Prior art

None found.
