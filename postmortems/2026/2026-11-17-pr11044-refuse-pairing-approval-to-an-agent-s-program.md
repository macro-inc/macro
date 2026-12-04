---
pr: 11044
title: "fix(harnesses): refuse pairing approval to an agent's program"
date: 2026-11-17
area: "harnesses"
crates:
  - "harnesses"
  - "sdk"
paths:
  - "Cargo.lock"
  - "crates/harnesses/AGENTS.md"
  - "crates/harnesses/Cargo.toml"
  - "crates/harnesses/src/inbound/axum_router.rs"
  - "crates/harnesses/src/inbound/axum_router/test.rs"
  - "packages/sdk/src/entities/harnesses/pairing.ts"
severity: user-facing
source: backfilled
---

# fix(harnesses): refuse pairing approval to an agent's program

[#11044](https://github.com/macro-inc/macro/pull/11044), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Approving a harness pairing lets the waiting daemon claim a long-lived harness token for the user's account. Pairing creation and claim take no credential, so a code-mode program could do the whole flow:
1. Start a pairing.
2. Approve it with its own credential.
3. Claim the token, or let someone else's macrod claim it.

`approve_pairing_handler` only refused scoped sessions.

## Fix

- `POST /harness-pairings/{code}/approve` refuses `macro_authorization::is_program_run` with 403. That is a credential signed for an agent or a routine run, or the code-mode header. The message tells the user to approve in Macro, under Settings, Machines.
- A person's approval from the web app is unchanged.
- The crate's router test depends on the crate with `test-utils`, which is listed in `cargo-shear`'s ignore list.

Red/green: `a_program_cannot_approve_a_pairing` failed on main, where the program reached the approve service. It passes now, and a person still approves.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
