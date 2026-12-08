---
pr: 12928
title: "fix(team-agents): finish every step of a teammate's removal"
date: 2026-12-02
area: "team-agents"
crates:
  - "agent_harness_service"
  - "authentication_service"
  - "connectors"
  - "team_agents"
  - "teams"
paths:
  - "crates/connectors/AGENTS.md"
  - "crates/connectors/src/domain/ports.rs"
  - "crates/connectors/src/domain/service.rs"
  - "crates/connectors/src/domain/service/test.rs"
  - "crates/connectors/src/domain/service/test/remove_all.rs"
  - "crates/connectors/src/inbound/axum_router.rs"
  - "crates/connectors/src/inbound/axum_router/test.rs"
  - "crates/connectors/src/inbound/test_support.rs"
  - "crates/connectors/src/outbound/hosted_connections.rs"
  - "crates/connectors/src/outbound/macro_connect/source.rs"
  - "crates/team_agents/AGENTS.md"
  - "crates/team_agents/src/domain/ports.rs"
  - "crates/team_agents/src/domain/service.rs"
  - "crates/team_agents/src/domain/service/removal.rs"
  - "crates/team_agents/src/domain/service/test.rs"
  - "crates/team_agents/src/domain/service/test/finish_removal.rs"
  - "crates/team_agents/src/inbound/axum_router.rs"
  - "crates/team_agents/src/inbound/axum_router/test.rs"
  - "crates/teams/src/domain/team_repo.rs"
  - "docs/design/agent-teammates.md"
  - "services/agent_harness_service/AGENTS.md"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/context.rs"
  - "services/authentication_service/src/outbound.rs"
  - "services/authentication_service/src/outbound/agent_connections.rs"
  - "services/authentication_service/src/outbound/agent_connections/test.rs"
  - "services/authentication_service/src/outbound/agent_mailboxes.rs"
  - "services/authentication_service/src/outbound/agent_mailboxes/test.rs"
  - "services/authentication_service/src/outbound/internal_cleanup.rs"
  - "services/authentication_service/src/server.rs"
severity: user-facing
source: "written"
---

# fix(team-agents): finish every step of a teammate's removal

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#12928](https://github.com/macro-inc/macro/pull/12928), merged 2026-12-02.

## Symptom

Removed agent teammates could retain repositories or membership, and operators could not finish removal through a route that required the already-deleted seat.

## Root cause

The removal flow retained workspace repositories and was addressed by seat. A missing seat blocked recovery of incomplete cleanup.

## Fix

`team_agents/src/domain/service/removal.rs` runs idempotent cleanup through repository and membership removal before taking the seat. An internal route can finish eligible seatless removals, and enrollment avoids issuing new credentials for a released computer.

## How it was found

Read-only dev inspection found retained repositories and a membership without its seat.

## Prevention

`crates/team_agents/src/domain/service/test/finish_removal.rs` checks ordering, retries, and rejected targets. The router and connector tests cover supporting paths.

## Prior art

- [#12898](https://github.com/macro-inc/macro/pull/12898): Added connection revocation during teammate removal.
