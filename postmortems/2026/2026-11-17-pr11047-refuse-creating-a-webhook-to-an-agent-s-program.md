---
pr: 11047
title: "fix(database-webhooks): refuse creating a webhook to an agent's program"
date: 2026-11-17
area: "database-webhooks"
crates:
  - "database_webhooks"
  - "databases"
  - "sdk"
paths:
  - "Cargo.lock"
  - "crates/database_webhooks/Cargo.toml"
  - "crates/database_webhooks/src/inbound/axum_router.rs"
  - "crates/database_webhooks/src/inbound/axum_router/test.rs"
  - "crates/databases/AGENTS.md"
  - "packages/sdk/src/entities/databases/database.ts"
severity: user-facing
source: enriched
---

# fix(database-webhooks): refuse creating a webhook to an agent's program

[#11047](https://github.com/macro-inc/macro/pull/11047), merged 2026-11-17.

## Symptom

Programs could create database webhooks whose credentials stayed valid after the run ended.

## Root cause

The webhook creation route did not distinguish direct user requests from program runs or bot principals.

## Fix

`database_webhooks/src/inbound/axum_router.rs` applies a direct-user middleware to creation. It rejects program and bot callers with 403.

## How it was found

The router regression received HTTP 201 with a pass-through layer.

## Prevention

`crates/database_webhooks/src/inbound/axum_router/test.rs` checks program refusal and direct user creation.

## Prior art

None found.
