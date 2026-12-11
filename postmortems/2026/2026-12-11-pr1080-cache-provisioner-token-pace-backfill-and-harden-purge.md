---
pr: 1080
title: "fix(passwords): cache provisioner token, pace backfill, and harden purge"
date: 2026-12-11
area: "passwords"
crates:
  - "passwords"
  - "document_storage_service"
paths:
  - "crates/passwords/passwords/core/src/service.rs"
  - "crates/passwords/passwords/core/src/service/lifecycle.rs"
  - "crates/passwords/passwords/core/src/service/vault_setup.rs"
  - "crates/passwords/passwords/core/src/service/vault_setup/test.rs"
  - "crates/passwords/passwords/outbound/src/vault_setup/openbao.rs"
  - "crates/passwords/passwords/outbound/src/vault_setup/openbao/test.rs"
  - "crates/passwords/passwords/tests/support/fakes.rs"
  - "postmortems/2026/2026-12-11-pr1080-cache-provisioner-token-pace-backfill-and-harden-purge.md"
  - "services/document_storage_service/src/passwords_cleanup.rs"
severity: user-facing
source: written
---

# fix(passwords): cache provisioner token, pace backfill, and harden purge

[#1080](https://github.com/macro-inc/macro-internal/pull/1080).

## Symptom

During a full-fleet team vault backfill, OpenBao overloaded and lost Raft quorum, causing provisioner logins to return HTTP 500. Newly created teams continued to be marked `setting_up`, blocking team deletion and account deletion for teams that never used Passwords; additionally, teams in `NeedsRecovery`, `Failed`, or metadata-only states without a namespace failed `purge_team` when no lifecycle role existed.

## Root cause

`OpenBaoVaultSetup` requested a new `macro-provisioner` token (plus KMS sign) on every `provision` and `namespace_exists` call, and `resume_vault_setup` processed up to 50 due teams per replica every 5 seconds with no per-pass cap or early stop on `Unavailable`. `request_missing_vault_setups` also kept inserting 100 `setting_up` rows every 30 seconds regardless of provider health, turning `has_team_data` true for every new team. In `lifecycle.rs`, `purge_team` only checked `namespace_exists` for `SettingUp` and called `purge_namespace` unconditionally for `Failed`, `NeedsRecovery`, and `None`.

## Fix

Cached the `macro-provisioner` session in `OpenBaoVaultSetup` (60-second max lease, 20-second refresh margin, single-flight refresh, one retry on cached 401/403). Capped `resume_vault_setup` to 5 non-busy attempts per pass per replica, stopped a pass on provider `Unavailable` while continuing past team-local `Incompatible`, reduced `BACKFILL_BATCH` to 25, and gated backfill behind a `provider_healthy` and drained-wave check in `passwords_cleanup.rs`. Extended `purge_team` to verify `namespace_exists` before `purge_namespace` for `Failed`, `NeedsRecovery`, and `None` without vault values when a provisioner is configured.

## How it was found

Trace and log investigation of HTTP 500 `openbao.login_provisioner` errors on team vault setup and team deletion flows, followed by code audit of `crates/passwords` and `services/document_storage_service`.

## Prevention

Added regression tests in `crates/passwords/passwords/outbound/src/vault_setup/openbao/test.rs` (token reuse, cached 403 refresh, fresh denial non-retry, lease-margin refresh) and `crates/passwords/passwords/core/src/service/vault_setup/test.rs` (per-pass cap, early stop on `Unavailable`, continuing past `Incompatible`, and `purge_team` across folder-only, `NeedsRecovery`, and `Failed` states).

## Prior art

None found (searched `postmortems/` and git history for `openbao`, `passwords`, `purge_team`, and `vault_setup`).
