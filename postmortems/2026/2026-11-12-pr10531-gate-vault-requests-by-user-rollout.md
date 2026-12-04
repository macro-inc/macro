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
source: backfilled
---

# fix(passwords): gate vault requests by user rollout

[#10531](https://github.com/macro-inc/macro/pull/10531), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Vault requests required a service-targeted flag in addition to the user's flag, so service targeting could deny access to enabled users. Retained cleanup work also stopped when rollout evaluation failed or was disabled.

## Fix

- Evaluate `enable-passwords-v1` only for the authenticated user, failing closed on disabled, missing or failed evaluations.
- Run cleanup, reconciliation and trusted internal erasure independently of flags, checking provider configuration before erasure and preserving retry state on failure.
- Allow empty maintenance passes without provider configuration and update the admission and lifecycle guidance.
- Cover per-user flag denial and evaluation errors, flag-independent retained-work recovery, and empty maintenance without provider calls. The package suite passed with three real-provider opt-in tests left unexecuted.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/passwords/src/domain/service/review_test.rs`

## Prior art

_not recorded_
