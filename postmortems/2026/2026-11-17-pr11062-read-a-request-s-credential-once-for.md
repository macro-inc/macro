---
pr: 11062
title: "fix(auth): read a request's credential once for authentication and scope"
date: 2026-11-17
area: "auth"
crates:
  - "agent_correlation"
  - "bots"
  - "documents"
  - "image_proxy_service"
  - "macro_auth"
  - "macro_authorization"
paths:
  - "Cargo.lock"
  - "crates/agent_correlation/AGENTS.md"
  - "crates/agent_correlation/Cargo.toml"
  - "crates/agent_correlation/src/domain.rs"
  - "crates/agent_correlation/src/inbound.rs"
  - "crates/agent_correlation/src/inbound/test.rs"
  - "crates/bots/src/inbound/channel_webhook_router/tests.rs"
  - "crates/documents/src/inbound/axum_router/tests.rs"
  - "crates/macro_auth/AGENTS.md"
  - "crates/macro_auth/Cargo.toml"
  - "crates/macro_auth/src/credential.rs"
  - "crates/macro_auth/src/credential/test.rs"
  - "crates/macro_auth/src/headers.rs"
  - "crates/macro_auth/src/lib.rs"
  - "crates/macro_authorization/AGENTS.md"
  - "crates/macro_authorization/src/inbound/axum/bot.rs"
  - "crates/macro_authorization/src/inbound/axum/harness.rs"
  - "crates/macro_authorization/src/inbound/axum/internal.rs"
  - "crates/macro_authorization/src/inbound/axum/macro_authorization.rs"
  - "crates/macro_authorization/src/inbound/axum/test.rs"
  - "crates/macro_authorization/src/inbound/axum/user.rs"
  - "crates/macro_authorization/src/inbound/axum/user/test.rs"
  - "crates/macro_authorization/src/inbound/axum/user_api_key.rs"
  - "services/image_proxy_service/src/api/test.rs"
severity: user-facing
source: enriched
---

# fix(auth): read a request's credential once for authentication and scope

[#11062](https://github.com/macro-inc/macro/pull/11062), merged 2026-11-17.

## Symptom

Certain requests could be authenticated under a scoped agent credential without that scope being enforced.

## Root cause

Authentication and agent correlation independently parsed credentials and could disagree about which one governed the request.

## Fix

Share `request_credential` from `macro_auth::credential` across authentication and scope checks. Check verified signed scopes consistently and reject conflicting credentials.

## How it was found

_not recorded_

## Prevention

`macro_auth/src/credential/test.rs`, `agent_correlation/src/inbound/test.rs`, and `macro_authorization/src/inbound/axum/test.rs` cover credential parsing, conflicts, and scope enforcement.

## Prior art

None found.
