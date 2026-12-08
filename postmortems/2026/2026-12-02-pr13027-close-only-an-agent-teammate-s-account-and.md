---
pr: 13027
title: "fix(connectors): close only an agent teammate's account, and announce what went"
date: 2026-12-02
area: "connectors"
crates:
  - "agent_harness_service"
  - "connectors"
  - "team_agents"
paths:
  - "crates/connectors/AGENTS.md"
  - "crates/connectors/src/domain/models.rs"
  - "crates/connectors/src/domain/ports.rs"
  - "crates/connectors/src/domain/service.rs"
  - "crates/connectors/src/domain/service/test.rs"
  - "crates/connectors/src/domain/service/test/remove_all.rs"
  - "crates/connectors/src/fake/source.rs"
  - "crates/connectors/src/inbound/axum_router.rs"
  - "crates/connectors/src/inbound/axum_router/test.rs"
  - "crates/connectors/src/inbound/test_support.rs"
  - "crates/connectors/src/lib.rs"
  - "crates/connectors/src/outbound/github_link.rs"
  - "crates/connectors/src/outbound/hosted_connections.rs"
  - "crates/connectors/src/outbound/macro_connect/source.rs"
  - "crates/connectors/src/outbound/native/source.rs"
  - "crates/team_agents/AGENTS.md"
  - "crates/team_agents/src/domain/service/removal.rs"
  - "services/agent_harness_service/AGENTS.md"
severity: user-facing
source: "written"
---

# fix(connectors): close only an agent teammate's account, and announce what went

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#13027](https://github.com/macro-inc/macro/pull/13027), merged 2026-12-02.

## Symptom

An internal connector cleanup could accept a human account, and partial cleanup could skip events for connections already removed.

## Root cause

`remove_all` accepted a general account ID and surfaced only an overall failure. `Source::close` also had a default implementation.

## Fix

`remove_all` takes `AgentAccount` and returns `ClosedConnections` with removed records and a failure. The router emits removal events for successful closes before returning any failure, and each source must implement `close`.

## How it was found

The issues were found during a pre-push audit.

## Prevention

`connectors/src/domain/service/test/remove_all.rs` and `inbound/axum_router/test.rs` cover scoping and partial outcomes.

## Prior art

- [#12928](https://github.com/macro-inc/macro/pull/12928): Added the agent teammate removal steps that call connector cleanup.
