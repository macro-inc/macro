---
pr: 9779
title: "fix(agent-harness): dispatch queued prompts when macrod reattaches a session"
date: 2026-11-05
area: "agent-harness"
crates:
  - "agent_harness"
  - "agent_session"
paths:
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_harness/src/domain/service/test/reattach.rs"
  - "crates/agent_session/src/domain/session/actors.rs"
severity: user-facing
source: enriched
---

# fix(agent-harness): dispatch queued prompts when macrod reattaches a session

[#9779](https://github.com/macro-inc/macro/pull/9779), merged 2026-11-05.

## Symptom

Prompts queued behind an interrupted turn could stay pending after the local agent connection reattached.

## Root cause

Reattach restored the durable queue but only a turn end or new prompt triggered dispatch. An idle restored session had neither.

## Fix

`deliver.rs` reports whether a session was reattached, and `queue.rs` dispatches queued prompts when that session is idle. The change also adds error logging for initialization and tool-presentation persistence failures.

## How it was found

Production traces showed repeated reattach and queue restoration without a subsequent dispatch.

## Prevention

`crates/agent_harness/src/domain/service/test/reattach.rs` covers delivery of a queued prompt after redial.

## Prior art

- [#9225](https://github.com/macro-inc/macro/pull/9225): Introduced session reattachment on reconnect.
