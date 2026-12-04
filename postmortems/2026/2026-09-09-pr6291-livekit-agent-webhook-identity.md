---
pr: 6291
title: "fix(calls): livekit agent webhook identity"
date: 2026-09-09
area: "calls"
crates:
  - "call"
paths:
  - "Cargo.lock"
  - "crates/call/Cargo.toml"
  - "crates/call/src/outbound/livekit_rtc_client.rs"
  - "crates/call/src/outbound/livekit_rtc_client/test.rs"
severity: user-facing
source: enriched
---

# fix(calls): livekit agent webhook identity

[#6291](https://github.com/macro-inc/macro/pull/6291), merged 2026-09-09.

## Symptom

Call participant webhooks could fail when a transcription agent joined with a non-user identity.

## Root cause

The parser in `crates/call/src/outbound/livekit_rtc_client.rs` propagated a user-ID parse error for non-user identities that fell outside the special case.

## Fix

The webhook parser retains valid user identities and treats other participant identities as absent. The event can continue without a user identity for an agent.

## How it was found

_not recorded_

## Prevention

`crates/call/src/outbound/livekit_rtc_client/test.rs` checks that agent join events are accepted and user join events retain the parsed identity.

## Prior art

None found.
