---
pr: 4256
title: "fix(paywall): stop capping free users by chat/document count (macro-1986)"
date: 2026-06-23
area: "paywall"
crates: []
paths:
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/document_cognition_service/src/api/chats/mod.rs"
  - "rust/cloud-storage/macro_middleware/Cargo.toml"
  - "rust/cloud-storage/macro_middleware/src/user_permissions/mod.rs"
  - "rust/cloud-storage/macro_middleware/src/user_permissions/validate_user_quota.rs"
severity: user-facing
source: backfilled
---

# fix(paywall): stop capping free users by chat/document count (macro-1986)

[#4256](https://github.com/macro-inc/macro/pull/4256), merged 2026-06-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Removes the relic count-based quota middleware so free users are no longer limited by their number of chats/documents.

Resolves macro-1986.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
