---
pr: 8705
title: "fix(email): compile approval snapshots with the outbound repository"
date: 2026-10-24
area: "email"
crates:
  - "email"
paths:
  - "crates/email/src/domain/send_attempt.rs"
severity: user-facing
source: backfilled
---

# fix(email): compile approval snapshots with the outbound repository

[#8705](https://github.com/macro-inc/macro/pull/8705), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

#8696 gated `crates/email`'s `send_attempt::approval` module on `inbound` + `ai_tools`, but its only callers are in the Postgres send-attempt repository (`outbound`). email-service and authentication-service build `email` with `outbound` and without `ai_tools`, so neither compiles on main and the dev deploy fails: [Deploy on Push run 40047373536](https://github.com/macro-inc/macro/actions/runs/40047373536), `error[E0599]: no method named matches_approved_request` / `persisted_request` in "Build email-service binaries" and "Build authentication-service binaries". This gates the module on `outbound` instead. That still leaves it out of the `calendar_service` build, which #8696 was fixing.

`cargo clippy -- -D warnings` passes for `email` with each feature set its consumers use: `http_client,outbound` (authentication-service), `axum,calendar_invitations,gmail_token,inbound,outbound,mailbox` (email-service), `inbound,ai_tools`, and `--all-features`, plus `calendar_service --all-features`.

The binaries the deploy failed on also build, with the same flags as `nix/cloud-storage.nix` (`deployServiceBinaryPackage`, default features, dev profile): `cargo build --locked --package authentication_service --bin authentication_service` and `cargo build --locked --package email_service --bin email_service --bin pubsub_workers`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
