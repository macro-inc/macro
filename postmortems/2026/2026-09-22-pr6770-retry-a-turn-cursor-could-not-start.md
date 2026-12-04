---
pr: 6770
title: "fix(agents): retry a turn Cursor could not start"
date: 2026-09-22
area: "agents"
crates:
  - "cursor_cloud_agents"
paths:
  - "crates/cursor_cloud_agents/src/api.rs"
  - "crates/cursor_cloud_agents/src/api/test.rs"
severity: user-facing
source: backfilled
---

# fix(agents): retry a turn Cursor could not start

[#6770](https://github.com/macro-inc/macro/pull/6770), merged 2026-09-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

`cargo test -p cursor_cloud_agents` — 201 pass, six new: the transient/non-transient status split, a rate-limited create and a rate-limited follow-up run each succeeding on the retry, a 502 gateway retried the same way (nothing here is rate-limit shaped), a transient outlasting the budget failing exactly as before, and a `validation_error` still costing exactly one POST. `cargo fmt --check`, `clippy --all-targets` and `cargo x deps --check` clean.

Not exercised in a browser: reproducing means getting GitHub to throttle Cursor.

## Prior art

_not recorded_
