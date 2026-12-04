---
pr: 9747
title: "fix(pipedream_mcp): turn an app on when it is connected again"
date: 2026-11-05
area: "pipedream_mcp"
crates:
  - "pipedream_mcp"
  - "src"
paths:
  - "crates/pipedream_mcp/AGENTS.md"
  - "crates/pipedream_mcp/src/domain/service/connect.rs"
  - "crates/pipedream_mcp/src/domain/service/connect/test.rs"
severity: user-facing
source: backfilled
---

# fix(pipedream_mcp): turn an app on when it is connected again

[#9747](https://github.com/macro-inc/macro/pull/9747), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Reconnecting an app the user had disabled can never succeed. Completing the
connection kept the stored row disabled, and the web app treats a disabled
result as a failed connect (`The requested connector was not enabled`). So the
user finishes OAuth, returns to Macro, sees "Failed to connect Google Drive",
and gets the same result on every retry.

The same row also reads as unconnected:

- the catalog row filters on `enabled`, so it offers **Connect**;
- agent discovery reports the app as not connected, so the agent keeps offering
  a Connect chip.

Both lead back into the same failing loop.

Product call: connecting again is how a user asks to use an app, so a completed
connection is turned on.

## Fix

- `pipedream_mcp`: `complete_pipedream_connection` (also reached by
  `recover_pipedream_connection`) and `complete_connect_connection` store
  `enabled: true`, instead of copying the previous row's state.
- The tests that pinned the old "disabled state preserved" behaviour now
  assert the app is turned on.
- `crates/pipedream_mcp/AGENTS.md`: a gotcha noting that a completed connection
  is always enabled.

MACRO-4149

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
