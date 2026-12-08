---
pr: 11122
title: "fix(auth): read the last access-token cookie, and keep the extractor's old reading"
date: 2026-11-17
area: "auth"
crates:
  - "agent_correlation"
  - "decode_jwt"
  - "macro_auth"
paths:
  - "crates/agent_correlation/src/inbound/test.rs"
  - "crates/decode_jwt/src/test.rs"
  - "crates/macro_auth/AGENTS.md"
  - "crates/macro_auth/src/credential.rs"
  - "crates/macro_auth/src/credential/test.rs"
  - "crates/macro_auth/src/headers.rs"
severity: user-facing
source: enriched
---

# fix(auth): read the last access-token cookie, and keep the extractor's old reading

[#11122](https://github.com/macro-inc/macro/pull/11122), merged 2026-11-17.

## Symptom

A stale duplicate access-token cookie could win, and requests supplying a usable token could be rejected by the compatibility extractor.

## Root cause

The unified credential parser chose the first duplicate cookie and imposed broader source-conflict rules on `AccessTokenExtractor` than its consumers expected.

## Fix

`macro_auth/src/credential.rs` records the last access-token cookie and first bearer. `AccessTokenExtractor` uses the bearer or cookie compatibility view while the scoped authorization path retains its stricter checks.

## How it was found

_not recorded_

## Prevention

`macro_auth/src/credential/test.rs`, `decode_jwt/src/test.rs`, and `agent_correlation/src/inbound/test.rs` cover token precedence and scope enforcement.

## Prior art

- [#11062](https://github.com/macro-inc/macro/pull/11062): Centralized credential reading and introduced both regressions.
