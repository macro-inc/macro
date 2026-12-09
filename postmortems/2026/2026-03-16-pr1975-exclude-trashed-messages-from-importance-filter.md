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
source: enriched
---

# fix(email): exclude trashed messages from importance filter and use inbox emailView for signal/noise

[#1975](https://github.com/macro-inc/macro/pull/1975), merged 2026-03-16.

## Symptom

Trashed drafts could pass the importance filter, and Inbox Signal and Noise could request all email.

## Root cause

The importance predicate in `dynamic/filters.rs` accepted drafts independently of the trash label. The presets in `soup-filter-presets.ts` selected the all-mail view.

## Fix

The dynamic filter excludes messages with the trash label from importance matches. The preview queries also add trash exclusions. The Signal and Noise presets request the inbox view.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/email/fixtures/email_dynamic_query.sql` adds a trashed draft. `rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/tests.rs` and `rust/cloud-storage/email/src/outbound/email_pg_repo/test/dynamic_query.rs` add filter-generation and integration coverage for trash exclusion.

## Prior art

- [#1821](https://github.com/macro-inc/macro/pull/1821): Earlier correction to the email-view parameter sent from the list.
