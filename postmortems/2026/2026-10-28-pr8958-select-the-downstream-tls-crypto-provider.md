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
source: backfilled
---

# fix(sync-service): select the downstream TLS crypto provider

[#8958](https://github.com/macro-inc/macro/pull/8958), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

DSS enables both Rustls crypto providers through workspace feature unification. Automatic provider selection panics when the sync router opens a secure downstream socket, leaving document subscriptions unanswered while the outer socket still responds to heartbeats.

## Fix

- Select the AWS-LC provider explicitly in the downstream WebSocket adapter, retaining WebPKI certificate validation, frame limits, and the dial timeout.
- Exercise the TLS handshake and failed-subscription notification in a regression test that reproduces the previous panic.
- Document the provider requirement for future transport changes.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
