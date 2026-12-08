---
pr: 13456
title: "fix(macrod): avoid reconnect credential deadlock and relaunch bugs"
date: 2026-12-03
area: "macrod"
crates:
  - "agent_harness"
  - "agent_session"
  - "coding_agent_worker"
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/StaleRuntimeCredentialNotice.tsx"
  - "crates/agent_harness/AGENTS.md"
  - "crates/agent_harness/src/domain/service/deliver.rs"
  - "crates/agent_harness/src/domain/service/test/runtime_credential.rs"
  - "crates/agent_harness/src/testing/helpers/agent.rs"
  - "crates/agent_session/src/domain/connection.rs"
  - "crates/agent_session/src/domain/connection/test.rs"
  - "crates/agent_session/src/domain/ports.rs"
  - "crates/agent_session/src/testing.rs"
  - "crates/coding_agent_worker/README.md"
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/credential.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/credential/test.rs"
severity: user-facing
source: enriched
---

# fix(macrod): avoid reconnect credential deadlock and relaunch bugs

[#13456](https://github.com/macro-inc/macro/pull/13456), merged 2026-12-03.

## Symptom

Reconnecting a fresh runtime could stall briefly and rotate a session's egress
credential. Restarting macrod for a stale credential could delay Stop or incorrectly
close the session.

## Root cause

The bind path could claim an unfinished handshake before credential lookup, and an
initialization race could skip the credential request. The relaunch path did not carry
cancellation and live-turn state through restart.

## Fix

`crates/agent_harness/src/domain/service/deliver.rs` asks for credentials before
binding, and the agent-session connection shares initialization between listing and
credential lookup. The macrod relaunch preserves turn state, observes cancellation, and
avoids an invalid restart. `StaleRuntimeCredentialNotice.tsx` removes the inactive
layout gap.

## How it was found

The reconnect, relaunch, and layout issues were identified during review of the
preceding credential-preservation change.

## Prevention

`crates/agent_harness/src/domain/service/test/runtime_credential.rs` covers reconnect
before session listing. `crates/agent_session/src/domain/connection/test.rs` and
`crates/coding_agent_worker/src/herdr/acp_agent/credential/test.rs` cover the
initialization and relaunch changes.

## Prior art

- [#12585](https://github.com/macro-inc/macro/pull/12585): Introduces credential preservation across reconnects.
