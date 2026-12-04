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
source: enriched
---

# fix(agent_harness): act for the owner after a connect card from an earlier turn

[#13178](https://github.com/macro-inc/macro/pull/13178), merged 2026-12-03.

## Symptom

Owners could receive approval prompts on every call after connecting an app through their agent's card.

## Root cause

`continuing_owner` recognized cards only from the latest turn, even when the owner had prompted every intervening turn.

## Fix

`crates/agent_harness/src/domain/app_connections.rs` and `domain/service/deliver.rs` use recorded turns to preserve owner attribution across owner-only follow-ups. Intervening system or other-user turns leave the continuation unattributed.

## How it was found

A production session log showed an owner using an earlier connect card and the resulting tool calls being held for approval.

## Prevention

`crates/agent_harness/src/domain/service/test/notifications.rs` and `crates/agent_session/src/domain/action_history/test.rs` cover continuation attribution and the recorded-turn lookup.

## Prior art

- [#11854](https://github.com/macro-inc/macro/pull/11854): Earlier work on continuing a turn after app connection.
