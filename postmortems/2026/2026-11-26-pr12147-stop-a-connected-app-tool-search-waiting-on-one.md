---
pr: 12147
title: "fix(code-mode): stop a connected-app tool search waiting on one slow app"
date: 2026-11-26
area: "code-mode"
crates:
  - "agent_code_mode"
  - "sdk"
paths:
  - "crates/agent_code_mode/Cargo.toml"
  - "crates/agent_code_mode/src/domain/connected_apps.rs"
  - "crates/agent_code_mode/src/domain/connected_apps/test.rs"
  - "packages/sdk/src/entities/connected-apps/connected-app.ts"
  - "packages/sdk/src/entities/connected-apps/namespace.ts"
severity: user-facing
source: backfilled
---

# fix(code-mode): stop a connected-app tool search waiting on one slow app

[#12147](https://github.com/macro-inc/macro/pull/12147), merged 2026-11-26.

## Symptom

_not recorded_

## Root cause

`macro.connectedApps.searchTools` lists every connected app's tools and returned only once the slowest app had answered. In one agent session, a custom MCP server took 13.1 s to answer `tools/list` (a 607 KB listing), so a search that matched only GitHub tools took 15.5 s. Over 7 days of production traffic, the search route ran 49 times with p50 1.1 s, p95 4.7 s and max 13.8 s. Two custom servers have a `tools/list` p95 of 9.5 s and 7.8 s; the slowest single answer took 15.5 s.

## Fix

- Each app's listing gets 5 s (`TOOL_LISTING_DEADLINE`). An app that misses it is reported in `unsearched`, the same as one whose listing failed, and the search logs which app was late. The program can still read that app with `app.tools()`.
- Each listing runs in its own task, so a late one still finishes after the search stops waiting. The listing resolves credentials first, and cancelling it could lose a refreshed OAuth token before it is saved.
- The SDK docs for `searchTools` mention the deadline.

Red (before the fix), new paused-clock test:

```
thread 'domain::connected_apps::test::a_search_does_not_wait_past_its_deadline_for_a_slow_app' panicked at crates/agent_code_mode/src/domain/connected_apps/test.rs:431:6:
the search waited a minute for an app that never answers: Elapsed(())
test result: FAILED. 4 passed; 1 failed
```

Green: `connected_apps` tests 5/5, clippy, `cargo fmt --check` and `just check` clean.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
