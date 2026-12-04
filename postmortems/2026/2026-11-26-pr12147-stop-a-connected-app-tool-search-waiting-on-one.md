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
source: enriched
---

# fix(code-mode): stop a connected-app tool search waiting on one slow app

[#12147](https://github.com/macro-inc/macro/pull/12147), merged 2026-11-26.

## Symptom

A connected-app tool search could take over 15 seconds even when the matching tools came from a responsive app.

## Root cause

`connected_apps.rs` waited for every listing, so a slow unrelated app set completion time.

## Fix

Each app listing has a five-second deadline for search. The result marks late apps unsearched, while their separate tasks can finish credential refresh and save.

## How it was found

An agent trace showed a 13.1-second tool listing delaying the search. A paused-clock test also reproduced the wait.

## Prevention

`crates/agent_code_mode/src/domain/connected_apps/test.rs` adds `a_search_does_not_wait_past_its_deadline_for_a_slow_app`.

## Prior art

None found.
