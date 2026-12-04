---
pr: 8958
title: "fix(sync-service): select the downstream TLS crypto provider"
date: 2026-10-28
area: "sync-service"
crates:
  - "sync_router"
paths:
  - "Cargo.lock"
  - "Cargo.toml"
  - "crates/sync_router/AGENTS.md"
  - "crates/sync_router/Cargo.toml"
  - "crates/sync_router/src/outbound/do_downstream.rs"
  - "crates/sync_router/src/session/test.rs"
severity: user-facing
source: enriched
---

# fix(sync-service): select the downstream TLS crypto provider

[#8958](https://github.com/macro-inc/macro/pull/8958), merged 2026-10-28.

## Symptom

A document subscription could go unanswered while its outer websocket stayed connected.

## Root cause

Rustls automatic crypto provider selection panicked on downstream TLS because the service enabled both providers through workspace features.

## Fix

The downstream adapter in `sync_router/src/outbound/do_downstream.rs` constructs TLS with AWS-LC explicitly. Certificate validation and websocket settings remain applied to the connection.

## How it was found

_not recorded_

## Prevention

`sync_router/src/session/test.rs` exercises the TLS handshake failure and its failed-subscription notification.

## Prior art

None found.
