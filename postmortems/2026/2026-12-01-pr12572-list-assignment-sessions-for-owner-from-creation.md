---
pr: 12572
title: "fix(agent-sessions): list assignment sessions for owner from creation"
date: 2026-12-01
area: "agent-sessions"
crates:
  - "agent_session"
  - "notification_service"
  - "soup"
paths:
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/model.rs"
  - "crates/agent_session/src/domain/model/test.rs"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/outbound/postgres.rs"
  - "crates/agent_session/src/outbound/postgres/test/follower.rs"
  - "crates/soup/AGENTS.md"
  - "docs/agent-guide/home.md"
  - "docs/agent-guide/notifications.md"
  - "services/notification_service/src/ping/test/delivered.rs"
severity: user-facing
source: enriched
---

# fix(agent-sessions): list assignment sessions for owner from creation

[#12572](https://github.com/macro-inc/macro/pull/12572), merged 2026-12-01.

## Symptom

The owner of an assignment-started agent session could not see it in Home or Agents or receive its notices until directly prompting it.

## Root cause

Task and project assignments created hidden sessions without an initial follower, and listings and notification checks only include followers of hidden sessions.

## Fix

`SessionPurpose::owner_follows` identifies standalone sessions started by task or project assignment. The repository inserts the owner follower in the same transaction as creation, while keeping the session hidden from other lists.

## How it was found

_not recorded_

## Prevention

`crates/agent_session/src/domain/model/test.rs`, `outbound/postgres/test/follower.rs`, and `services/notification_service/src/ping/test/delivered.rs` cover ownership, persistence, and notification delivery.

## Prior art

None found.
