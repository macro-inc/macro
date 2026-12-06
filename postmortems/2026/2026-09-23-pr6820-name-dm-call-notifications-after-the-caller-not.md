---
pr: 6820
title: "fix(call): name DM call notifications after the caller, not the callee"
date: 2026-09-23
area: "call"
crates:
  - "call"
  - "channels"
paths:
  - "crates/call/src/domain/ports.rs"
  - "crates/call/src/domain/service.rs"
  - "crates/call/src/domain/service/test.rs"
  - "crates/call/src/outbound/pg_call_repo.rs"
  - "crates/call/src/outbound/pg_call_repo/test.rs"
  - "crates/channels/src/outbound/channel_name.rs"
severity: user-facing
source: enriched
---

# fix(call): name DM call notifications after the caller, not the callee

[#6820](https://github.com/macro-inc/macro/pull/6820), merged 2026-09-23.

## Symptom

A mobile incoming-call notification for a direct message could show the recipient's own name.

## Root cause

`CallService::get_or_create_call` resolved a single channel name from the caller's perspective. A direct message is named for the other participant.

## Fix

`CallRepository` resolves channel names for each recipient through `resolve_channel_name_for_viewers`. The call service groups recipients by their resolved names for VoIP, push, and stored notification metadata.

## How it was found

_not recorded_

## Prevention

`call/src/domain/service/test.rs` covers direct message, named channel, and unnamed group grouping. `call/src/outbound/pg_call_repo/test.rs` adds viewer-specific name resolution coverage.

## Prior art

None found.
