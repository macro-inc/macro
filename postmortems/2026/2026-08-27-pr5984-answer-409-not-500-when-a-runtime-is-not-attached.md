---
pr: 5984
title: "fix(agent-session): answer 409, not 500, when a runtime is not attached"
date: 2026-08-27
area: "agent-session"
crates:
  - "agent_session"
paths:
  - "crates/agent_session/src/inbound/axum_router.rs"
  - "crates/agent_session/src/inbound/axum_router/test.rs"
severity: user-facing
source: enriched
---

# fix(agent-session): answer 409, not 500, when a runtime is not attached

[#5984](https://github.com/macro-inc/macro/pull/5984), merged 2026-08-27.

## Symptom

Prompting an agent session with no attached runtime returned a generic HTTP 500.

## Root cause

`AgentSessionApiError::into_response` handled `AgentSessionError::Disconnected` through its generic server-error branch.

## Fix

`axum_router.rs` maps the disconnected state to HTTP 409 with an explanatory response body and logs it at info level.

## How it was found

The PR body records a session control POST returning HTTP 500.

## Prevention

`a_session_whose_runtime_is_gone_is_a_409` in `crates/agent_session/src/inbound/axum_router/test.rs` verifies the status and reason.

## Prior art

- [#5821](https://github.com/macro-inc/macro/pull/5821): earlier revision of the same disconnected-runtime response fix.
