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
source: enriched
---

# fix(pipedream_mcp): turn an app on when it is connected again

[#9747](https://github.com/macro-inc/macro/pull/9747), merged 2026-11-05.

## Symptom

Reconnecting a disabled integration could finish OAuth and still show a failure every time.

## Root cause

The connection completion methods in `pipedream_mcp/src/domain/service/connect.rs` reused the disabled flag. A disabled result was then interpreted as unsuccessful by the app.

## Fix

`complete_pipedream_connection` and `complete_connect_connection` write `enabled: true` after a completed connection. The recovery path uses the same enabled completion.

## How it was found

_not recorded_

## Prevention

`crates/pipedream_mcp/src/domain/service/connect/test.rs` now expects reconnecting to enable the app.

## Prior art

None found.
