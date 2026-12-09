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
source: enriched
---

# fix(email): compile approval snapshots with the outbound repository

[#8705](https://github.com/macro-inc/macro/pull/8705), merged 2026-10-24.

## Symptom

Email and authentication service builds failed with missing send-attempt methods.

## Root cause

`send_attempt.rs` compiled approval snapshots only with `inbound` and `ai_tools`, but the outbound Postgres repository called those methods.

## Fix

Gate the approval module on `outbound`. Service builds that use the repository now compile its approval methods.

## How it was found

The build jobs reported missing `matches_approved_request` and `persisted_request` methods.

## Prevention

No new regression test added.

## Prior art

- [#8696](https://github.com/macro-inc/macro/pull/8696): Introduced the feature gate that omitted approval snapshots from outbound builds.
