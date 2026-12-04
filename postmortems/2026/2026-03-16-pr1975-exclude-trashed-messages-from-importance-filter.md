---
pr: 1975
title: "fix(email): exclude trashed messages from importance filter and use inbox emailView for signal/noise"
date: 2026-03-16
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/soup-filter-presets.ts"
  - "rust/cloud-storage/email/.sqlx/query-1b6de2ef7fb060a48639ccdae7a8de85596b43caad2085e6dc9e3c6c3430e5c1.json"
  - "rust/cloud-storage/email/.sqlx/query-292a3b8e05a93f73487443c08b705736e45e0800075902bb4a660c2e39988302.json"
  - "rust/cloud-storage/email/.sqlx/query-4d652400e96ad57cb53adcedd99748bd8f44753a5511d83d99e6124ec31a00eb.json"
  - "rust/cloud-storage/email/.sqlx/query-815adc4c19436f160e5685d1f9d8b3874b4445d1e0aac343e6e077d7df5b1e32.json"
  - "rust/cloud-storage/email/.sqlx/query-c00b010b70c1314694f0aa9f47c3ed778531e5d06c0f0436f63858281fd682e3.json"
  - "rust/cloud-storage/email/fixtures/email_dynamic_query.sql"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/filters.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/tests.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/preview_views/draft.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/preview_views/important.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/preview_views/starred.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/preview_views/user_label.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/test/dynamic_query.rs"
severity: user-facing
source: backfilled
---

# fix(email): exclude trashed messages from importance filter and use inbox emailView for signal/noise

[#1975](https://github.com/macro-inc/macro/pull/1975), merged 2026-03-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **Importance filter excludes TRASH**: The dynamic query importance=true message filter now wraps its conditions with a NOT EXISTS check for the TRASH label. Previously, a trashed draft (is_draft=true + TRASH label) would still pass the importance filter since is_draft=TRUE was evaluated unconditionally.
- **Inbox signal/noise emailView**: Changed the emailView for the inbox signal and noise tab presets from all to inbox so the backend correctly scopes the soup request to inbox messages. Also removed a duplicate emailView property that was outside queryFilters in the signal preset.
- **Test coverage**: Added a trashed-draft fixture (thread 9) and an integration test (test_importance_true_excludes_trashed_drafts) plus a unit test (test_build_message_email_filter_importance_true_excludes_trash) to verify the TRASH exclusion.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/tests.rs`

## Prior art

_not recorded_
