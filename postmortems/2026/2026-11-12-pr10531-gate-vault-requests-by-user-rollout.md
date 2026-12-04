---
pr: 10531
title: "fix(passwords): gate vault requests by user rollout"
date: 2026-11-12
area: "passwords"
crates:
  - "document_storage_service"
  - "passwords"
paths:
  - "crates/passwords/AGENTS.md"
  - "crates/passwords/src/domain/ports.rs"
  - "crates/passwords/src/domain/service.rs"
  - "crates/passwords/src/domain/service/fakes.rs"
  - "crates/passwords/src/domain/service/lifecycle.rs"
  - "crates/passwords/src/domain/service/lifecycle/test.rs"
  - "crates/passwords/src/domain/service/review_test.rs"
  - "crates/passwords/src/inbound/router/test.rs"
  - "crates/passwords/src/inbound/router/test/admission.rs"
  - "crates/passwords/src/outbound/availability.rs"
  - "crates/passwords/src/outbound/availability/test.rs"
  - "crates/passwords/src/outbound/openbao/test.rs"
  - "docs/design/passwords.md"
  - "services/document_storage_service/AGENTS.md"
severity: user-facing
source: enriched
---

# fix(passwords): gate vault requests by user rollout

[#10531](https://github.com/macro-inc/macro/pull/10531), merged 2026-11-12.

## Symptom

Vault access could be denied for a user with the rollout enabled, and retained cleanup could stop when flag evaluation failed.

## Root cause

User requests required both user and service flag checks. Cleanup also depended on rollout evaluation.

## Fix

The vault evaluates `enable-passwords-v1` for the authenticated user and fails closed for denied or unavailable evaluations. Cleanup and internal erasure run independently and retain retry state when provider setup is unavailable.

## How it was found

_not recorded_

## Prevention

The PR body records coverage for per-user denial and evaluation errors, flag-independent cleanup, and empty maintenance passes.

## Prior art

None found.
