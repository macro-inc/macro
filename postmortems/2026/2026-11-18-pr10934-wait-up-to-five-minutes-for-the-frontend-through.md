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
source: backfilled
---

# fix(xtask): wait up to five minutes for the frontend through the proxy

[#10934](https://github.com/macro-inc/macro/pull/10934), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

`run_local` gave the HTTPS proxy 45 s to serve Vite's first `/app/` page. A cold dev server optimizes its dependencies on that request, and on a loaded machine that takes longer, so bring-up failed on stacks that were only slow.

## Fix

- `frontend.rs`: the proxy probe waits 300 s by default, retrying every 2 s (502s from the proxy count as retryable).
- `MACRO_LOCAL_FRONTEND_READY_SECS` overrides the deadline. A value that is not a positive whole number is an error, not a silent default.
- A real failure still stops bring-up; the error now names the deadline and the override.
- `docs/development/running-locally.md` documents both.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
