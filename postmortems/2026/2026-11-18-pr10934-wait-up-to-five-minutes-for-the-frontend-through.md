---
pr: 10934
title: "fix(xtask): wait up to five minutes for the frontend through the proxy"
date: 2026-11-18
area: "xtask"
crates: []
paths:
  - "docs/development/running-locally.md"
  - "tooling/xtask/crates/xtask_local/src/local/frontend.rs"
  - "tooling/xtask/crates/xtask_local/src/local/frontend/test.rs"
severity: internal
source: enriched
---

# fix(xtask): wait up to five minutes for the frontend through the proxy

[#10934](https://github.com/macro-inc/macro/pull/10934), merged 2026-11-18.

## Symptom

Local stack startup could fail when a cold frontend took longer than 45 seconds to respond through the HTTPS proxy.

## Root cause

The startup probe in `frontend.rs` used a fixed short deadline for the first page, which can trigger Vite dependency optimization.

## Fix

The proxy probe retries every two seconds and defaults to a 300-second deadline. It validates a positive whole-number override and reports the configured deadline on failure.

## How it was found

_not recorded_

## Prevention

`tooling/xtask/crates/xtask_local/src/local/frontend/test.rs` adds readiness configuration coverage.

## Prior art

None found.
