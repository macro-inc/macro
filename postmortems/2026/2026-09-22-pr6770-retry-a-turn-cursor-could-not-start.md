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
source: enriched
---

# fix(agents): retry a turn Cursor could not start

[#6770](https://github.com/macro-inc/macro/pull/6770), merged 2026-09-22.

## Symptom

An agent prompt failed to start after the hosted runtime returned HTTP 429 while obtaining a repository installation credential.

## Root cause

The API client in `cursor_cloud_agents/src/api.rs` made a single attempt to create the agent or start its follow-up run.

## Fix

Both turn-start POSTs use a bounded retry schedule of 2, 10, and 30 seconds for transient response statuses. The classifier uses the HTTP status so it can handle different error envelope formats.

## How it was found

The failed production turn showed a 429 rate-limit response in the session error display.

## Prevention

`crates/cursor_cloud_agents/src/api/test.rs` adds rate-limit and gateway-failure retries with an instant test schedule.

## Prior art

- [#6584](https://github.com/macro-inc/macro/pull/6584): Earlier recovery for a branch verification failure during hosted agent startup.
