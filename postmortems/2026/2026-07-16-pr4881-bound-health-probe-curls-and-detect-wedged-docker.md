---
pr: 4881
title: "fix(xtask): bound health-probe curls and detect wedged Docker port forwarding in doctor-local"
date: 2026-07-16
area: "xtask"
crates: []
paths:
  - "tooling/xtask/crates/xtask_local/src/local/doctor.rs"
  - "tooling/xtask/crates/xtask_local/src/local/frontend.rs"
  - "tooling/xtask/crates/xtask_local/src/local/fusionauth.rs"
  - "tooling/xtask/crates/xtask_local/src/local/mod.rs"
severity: internal
source: enriched
---

# fix(xtask): bound health-probe curls and detect wedged Docker port forwarding in doctor-local

[#4881](https://github.com/macro-inc/macro/pull/4881), merged 2026-07-16.

## Symptom

Local stack startup could wait far beyond its health-check budget when Docker port forwarding stalled.

## Root cause

Probe requests had no per-attempt timeout, and configured host port bindings could fail to become active inside Docker Desktop.

## Fix

The local orchestrator bounds probe requests with `--max-time 3`. `tooling/xtask/crates/xtask_local/src/local/doctor.rs` checks configured versus active bindings and reports mismatches.

## How it was found

A nominal two-minute LocalStack health wait ran for 17 minutes.

## Prevention

No new regression test added.

## Prior art

None found.
