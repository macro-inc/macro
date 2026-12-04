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
source: backfilled
---

# fix(account-managers): refuse asking, approving and claiming to an agent's program

[#11027](https://github.com/macro-inc/macro/pull/11027), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

A code-mode program acting as the owner could approve an outside account's pending request to manage the account. The outside account would then claim a lasting manager credential for it. A program could also claim that credential itself and return it to the model.

## Fix

- These routes refuse a program with 403: `POST /account-managers` (ask), `POST /account-managers/{id}/response` when the decision is approve, and `POST /account-managers/{id}/token` (claim).
  - A program is a credential signed for an agent or a routine run, or a request with the code-mode header (`macro_authorization::is_program_run`).
  - The message says a person approves from the DM card or Settings, and an agent account asks and claims with its own API key.
- Declining and revoking stay open to programs, because they only take access away.
- Agent accounts are unaffected. `team_agents` mints them their own user API key, which signs no agent, and the starter agent sends it as `x-macro-user-api-key`.
- The SDK README and the crate's `AGENTS.md` say so. The refusal logs the grant id.

Red/green: `a_program_cannot_request_approve_or_claim_a_manager` failed on main, because the program reached the service and got 409. It passes now. Further tests show that a person reaches the service, and that a program may still decline or revoke.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
