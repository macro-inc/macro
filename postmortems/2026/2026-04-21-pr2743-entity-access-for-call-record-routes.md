---
pr: 2743
title: "fix(call): entity access for call record routes"
date: 2026-04-21
area: "call"
crates: []
paths:
  - "rust/cloud-storage/call/src/domain/ports.rs"
  - "rust/cloud-storage/call/src/domain/service.rs"
  - "rust/cloud-storage/call/src/inbound/axum_router.rs"
severity: user-facing
source: enriched
---

# fix(call): entity access for call record routes

[#2743](https://github.com/macro-inc/macro/pull/2743), merged 2026-04-21.

## Symptom

Someone with view access to a channel but without member access could not use its
call-record routes.

## Root cause

Call-record handlers and the corresponding `CallService` methods required an
`EntityAccessReceipt<MemberParticipantRole>`.

## Fix

`rust/cloud-storage/call/src/inbound/axum_router.rs` extracts `ViewAccessLevel` for the
call-record endpoints. `call/src/domain/ports.rs` and `call/src/domain/service.rs` use
matching receipt types.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
