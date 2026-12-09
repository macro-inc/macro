---
pr: 7229
title: "fix(cursor): stream cursor.com runs into an idle session live"
date: 2026-09-29
area: "cursor"
crates:
  - "agent_harness"
  - "cursor_cloud_agents"
paths:
  - "crates/agent_harness/src/outbound/cursor/manager/test.rs"
  - "crates/cursor_cloud_agents/src/domain/service.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test/fold.rs"
  - "crates/cursor_cloud_agents/src/testing.rs"
  - "docs/CURSOR_AGENT_TRANSPORT.md"
severity: user-facing
source: enriched
---

# fix(cursor): stream cursor.com runs into an idle session live

[#7229](https://github.com/macro-inc/macro/pull/7229), merged 2026-09-29.

## Symptom

Runs started directly in the external coding agent did not appear live in the open session. A completed run could also fail to appear until reload.

## Root cause

`sync_foreign_runs` followed external runs with emission disabled and requested a reload only after completion. Silent activity could also leave the session eligible for idle cleanup.

## Fix

`crates/cursor_cloud_agents/src/domain/service.rs` publishes mirrored frames live and checkpoints them. The session receives activity while the external run progresses and can replay the journal on later loads.

## How it was found

Development traces showed thousands of mirrored frames without visible updates and an idle close on the same tick as a reload request.

## Prevention

`crates/agent_harness/src/outbound/cursor/manager/test.rs` checks live streaming and checkpointing. `crates/cursor_cloud_agents/src/domain/service/test.rs` checks delivery and repeat mirror ticks.

## Prior art

- [#7082](https://github.com/macro-inc/macro/pull/7082): Earlier fix for interactions between prompts and the same external-run mirror.
