---
pr: 10987
title: "fix(call): refuse call tokens to a program by its signed claims"
date: 2026-11-17
area: "call"
crates:
  - "call"
  - "sdk"
paths:
  - "crates/call/AGENTS.md"
  - "crates/call/src/inbound/axum_router.rs"
  - "crates/call/src/inbound/axum_router/meetings.rs"
  - "crates/call/src/inbound/axum_router/test.rs"
  - "docs/design/sdk-calls.md"
  - "packages/sdk/src/entities/calls/call-record.ts"
  - "packages/sdk/src/entities/channels/channel.ts"
  - "packages/sdk/src/entities/meetings/meeting.ts"
severity: user-facing
source: enriched
---

# fix(call): refuse call tokens to a program by its signed claims

[#10987](https://github.com/macro-inc/macro/pull/10987), merged 2026-11-17.

## Symptom

Automated program requests could be issued call credentials even though the route intended to restrict them.

## Root cause

The authenticated call routes relied on a request marker and did not classify program identity from signed credentials.

## Fix

The call router uses `macro_authorization::is_program_run` to refuse program requests before issuing authenticated call tokens. It retains the existing handling for guest and direct-user requests.

## How it was found

_not recorded_

## Prevention

`crates/call/src/inbound/axum_router/test.rs` covers refusal of program credentials and accepted user calls.

## Prior art

- [#10941](https://github.com/macro-inc/macro/pull/10941): Added the common program-identity authorization rule.
