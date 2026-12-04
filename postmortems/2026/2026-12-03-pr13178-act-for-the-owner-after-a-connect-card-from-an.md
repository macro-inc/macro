---
pr: 13178
title: "fix(agent_harness): act for the owner after a connect card from an earlier turn"
date: 2026-12-03
area: "agent_harness"
crates:
  - "agent_harness"
  - "agent_session"
  - "soup_realtime"
paths:
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/app_connections.rs"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/test/notifications.rs"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/action_history.rs"
  - "crates/agent_session/src/domain/action_history/test.rs"
  - "crates/agent_session/src/domain/service.rs"
  - "crates/soup_realtime/src/inbound/kafka_consumer/test/agent_session_events.rs"
severity: user-facing
source: backfilled
---

# fix(agent_harness): act for the owner after a connect card from an earlier turn

[#13178](https://github.com/macro-inc/macro/pull/13178), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Task: stop asking for permissions when not needed. Owners got an approval prompt for every one of their own agent's calls after connecting an app from its connect card.

## Fix

An `app.connected` continuation now acts for the owner when the connect button came from the owner's latest turn or an earlier one with only turns prompted for the owner since, read from the durable log (`recorded_turns`). A button with someone else's turn or a system turn after it still acts for nobody.

## How it was found

_not recorded_

## Prevention

New harness tests: `an_app_connected_after_the_owner_asked_again_acts_for_the_owner` (the reported case; fails before the fix), plus three that stay acting for nobody: a card from someone else's turn with the owner prompting last, an owner's card followed by someone else's turn, and an owner's card followed by a system turn. `recorded_turns` unit tests cover turn order, actors, system turns and last text. The `agent_harness` lib suite (608 tests) and the existing connect-continuation tests pass locally against a fresh Postgres. Not checked on dev; that needs a deploy and a fresh connect.

## Prior art

_not recorded_
