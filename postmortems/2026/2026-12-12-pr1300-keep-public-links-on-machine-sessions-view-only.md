---
pr: 1300
title: "fix(agent-sessions): keep public links on machine sessions view-only"
date: 2026-12-12
area: "agent-sessions"
crates:
  - "agent_session_core"
  - "agent_session_outbound"
  - "agent_session_inbound"
  - "agent_harness_core"
  - "agent_harness_service"
  - "web"
paths:
  - ".sqlx/query-3592e4e96fd8a0e4778b3e1a89dfcf95ac54f8e34c733a300252b90bcce350f7.json"
  - "Cargo.lock"
  - "apps/web/src/features/block-agent/component/agent-session-header.tsx"
  - "apps/web/src/features/block-agent/core/session-runtime.test.ts"
  - "apps/web/src/features/block-agent/core/session-runtime.ts"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.tsx"
  - "apps/web/src/lib/core/component/TopBar/linkShare.test.ts"
  - "apps/web/src/lib/core/component/TopBar/linkShare.ts"
  - "crates/ai/sessions/agent_harness/core/src/model/test.rs"
  - "crates/ai/sessions/agent_harness/core/src/telemetry.rs"
  - "crates/ai/sessions/agent_session/core/Cargo.toml"
  - "crates/ai/sessions/agent_session/core/src/error.rs"
  - "crates/ai/sessions/agent_session/core/src/sharing.rs"
  - "crates/ai/sessions/agent_session/core/src/sharing/test.rs"
  - "crates/ai/sessions/agent_session/inbound/src/axum_router.rs"
  - "crates/ai/sessions/agent_session/outbound/src/postgres/sharing.rs"
  - "crates/ai/sessions/agent_session/outbound/src/postgres/sharing/test.rs"
  - "services/agent_harness_service/src/coding_agents.rs"
  - "postmortems/2026/2026-12-12-pr1300-keep-public-links-on-machine-sessions-view-only.md"
severity: user-facing
source: written
---

# fix(agent-sessions): keep public links on machine sessions view-only

[#1300](https://github.com/macro-inc/macro-internal/pull/1300).

## Symptom

An agent session whose agent runs on a person's paired machine could be given
a public link at Comment or Edit, which lets any signed-in account steer that
agent. A session sharing update made under an agent scope that may not share
could still change the link.

## Root cause

The session sharing policy (`validate` in `agent_session_core::sharing`)
refused only Owner on links and knew nothing about where the session runs.
The session repository writes links with its own SQL instead of
`update_link_share`, so it skipped the scope check that helper makes; team
shares were refused only deep in storage, which surfaced as an internal error.

## Fix

The service now refuses a new public link above View on a session that runs on
a machine, read from the session row through `SessionSharingRepo::runs_on_machine`,
and calls `refuse_sharing` for link and team-share changes before writing. The
share dialog offers only "Can view" on such a session's public link and says why.

## How it was found

Code reading during a security review.

## Prevention

Unit tests for each refusal and for the flows that keep working, a database
test for `runs_on_machine`, and a test that it agrees with
`AgentKind::for_session` for every fixed bot and slug.

## Prior art

- #10668 (`feat(suggestions): check session scopes wherever code mode can call`)
  added the scoped-grant refusals; the session repository's own link SQL was
  not among the writes it covered.
