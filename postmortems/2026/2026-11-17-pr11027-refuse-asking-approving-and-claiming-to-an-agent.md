---
pr: 11027
title: "fix(account-managers): refuse asking, approving and claiming to an agent's program"
date: 2026-11-17
area: "account-managers"
crates:
  - "account_manager"
  - "sdk"
paths:
  - "Cargo.lock"
  - "crates/account_manager/AGENTS.md"
  - "crates/account_manager/Cargo.toml"
  - "crates/account_manager/src/inbound/axum_router.rs"
  - "crates/account_manager/src/inbound/axum_router/test.rs"
  - "packages/sdk/README.md"
severity: user-facing
source: enriched
---

# fix(account-managers): refuse asking, approving and claiming to an agent's program

[#11027](https://github.com/macro-inc/macro/pull/11027), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Account-manager request, approval, and credential issuance accepted program credentials through the same route handlers as direct requests.

## Fix

The handlers in `account_manager/src/inbound/axum_router.rs` reject agent program requests for those grant-creating actions. Decline and revocation retain their existing authorization paths.

## How it was found

_not recorded_

## Prevention

`account_manager/src/inbound/axum_router/test.rs` adds `a_program_cannot_request_approve_or_claim_a_manager`.

## Prior art

- [#10957](https://github.com/macro-inc/macro/pull/10957): Applied a related program boundary to credential issuance.
