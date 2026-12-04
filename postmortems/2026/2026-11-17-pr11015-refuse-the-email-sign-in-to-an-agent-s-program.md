---
pr: 11015
title: "fix(auth): refuse the email sign-in to an agent's program"
date: 2026-11-17
area: "auth"
crates:
  - "authentication_service"
  - "code_execution"
  - "macro_authorization"
  - "mcp_auth_proxy"
paths:
  - "crates/code_execution/AGENTS.md"
  - "crates/macro_authorization/AGENTS.md"
  - "crates/macro_authorization/src/inbound.rs"
  - "crates/macro_authorization/src/inbound/axum.rs"
  - "crates/macro_authorization/src/inbound/axum/program.rs"
  - "crates/macro_authorization/src/lib.rs"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/login.rs"
  - "services/authentication_service/src/api/middleware/mod.rs"
  - "services/authentication_service/src/api/middleware/refuse_program_sign_in.rs"
  - "services/authentication_service/src/api/middleware/refuse_program_sign_in/test.rs"
  - "services/authentication_service/src/api/oauth.rs"
  - "services/mcp_auth_proxy/AGENTS.md"
  - "services/mcp_auth_proxy/src/inbound/axum_router.rs"
  - "services/mcp_auth_proxy/src/inbound/axum_router/test.rs"
severity: user-facing
source: enriched
---

# fix(auth): refuse the email sign-in to an agent's program

[#11015](https://github.com/macro-inc/macro/pull/11015), merged 2026-11-17.

## Symptom

A code-mode program could use email sign-in to obtain a human session or MCP account grant.

## Root cause

The passwordless entry points did not refuse program-attributed requests.

## Fix

Apply the shared program sign-in refusal to passwordless routes in authentication service and the MCP auth proxy. Return HTTP 403 before code creation or exchange for requests identified as program runs.

## How it was found

_not recorded_

## Prevention

Add refusal coverage in `services/authentication_service/src/api/middleware/refuse_program_sign_in/test.rs` and `services/mcp_auth_proxy/src/inbound/axum_router/test.rs`.

## Prior art

None found.
