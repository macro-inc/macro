---
pr: 9077
title: "fix(email): exclude spam and trash from all mail"
date: 2026-10-31
area: "email"
crates:
  - "cache-wasm"
  - "client"
  - "complete_graph"
  - "document_storage_service"
  - "email"
  - "email_api_client"
  - "email_db_client"
  - "item_filter_index"
  - "soup_filter_cache_adapter"
  - "soup_filter_projection"
  - "web"
paths:
  - ".github/workflows/android-play-release.yml"
  - ".github/workflows/android-release-drift.yml"
  - ".github/workflows/android-release-watch.yml"
  - ".github/workflows/web-app-check-main.yml"
  - ".sqlx/query-28cb329b5b45284d8b0444bdfb24fa3b21b3ea457c0a3e9997aa7e32398ffdde.json"
  - ".sqlx/query-403198c6f81508920f70613d82636d5801f53a6071a14b6e0d190466ff2ba750.json"
  - ".sqlx/query-70cee10f9cf6e3f2b7aa171670924806e84d4c37e89259e2ed0fb60ec379bf9d.json"
  - ".sqlx/query-eba1b3c051a9a314d874e42dd23b42abb5b2f9a4a49025139e7371496a3462d4.json"
  - "Cargo.lock"
  - "apps/web/AGENTS.md"
  - "apps/web/min-native-build.json"
  - "apps/web/src/features/task-composer/primitives/task-composer.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/mail-projection-capsules.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/mail-projection-harness.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/mail-projection.browser.e2e.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/mail-tabs.browser.e2e.ts"
  - "apps/web/src/lib/queries/email/graphql/draft.test.ts"
  - "apps/web/src/lib/queries/email/graphql/optimistic-thread.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/mail-cache-profile.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/mail-cache-profile.ts"
  - "apps/web/tauri/src-tauri/gen/android/app/build.gradle.kts"
  - "apps/web/tauri/src-tauri/gen/apple/NotificationServiceExtension/Info.plist"
  - "apps/web/tauri/src-tauri/gen/apple/ShareExtension/Info.plist"
  - "apps/web/tauri/src-tauri/gen/apple/app_iOS/Info.plist"
  - "apps/web/tauri/src-tauri/gen/apple/project.yml"
  - "apps/web/tauri/src-tauri/tauri.android.conf.json"
  - "apps/web/tauri/src-tauri/tauri.ios.conf.json"
  - "crates/client/cache-wasm/AGENTS.md"
  - "crates/client/cache-wasm/Cargo.toml"
  - "crates/complete_graph/AGENTS.md"
  - "crates/complete_graph/src/edges.rs"
  - "crates/complete_graph/src/lib.rs"
  - "crates/complete_graph/src/mail_cache_profile.rs"
  - "crates/complete_graph/src/mail_cache_profile/test.rs"
  - "crates/complete_graph/src/schema/test.rs"
  - "crates/email/AGENTS.md"
  - "crates/email/fixtures/email_all_mail.sql"
  - "crates/email/src/domain/models/mail_projection.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/filters.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/tests.rs"
  - "crates/email/src/outbound/email_pg_repo/preview.rs"
  - "crates/email/src/outbound/email_pg_repo/preview_views.rs"
  - "crates/email/src/outbound/email_pg_repo/preview_views/all_mail.rs"
  - "crates/email/src/outbound/email_pg_repo/test.rs"
  - "crates/email/src/outbound/email_pg_repo/test/all_mail.rs"
  - "crates/email/src/outbound/email_pg_repo/thread.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/gmail/convert/thread.rs"
  - "crates/email_api_client/src/outbound/gmail/convert/thread/test.rs"
  - "crates/email_db_client/AGENTS.md"
  - "crates/email_db_client/src/threads/update.rs"
  - "crates/item_filter_index/AGENTS.md"
  - "crates/item_filter_index/src/mail.rs"
  - "crates/item_filter_index/src/properties.rs"
  - "crates/soup_filter_cache_adapter/AGENTS.md"
  - "crates/soup_filter_cache_adapter/src/mail.rs"
  - "crates/soup_filter_cache_adapter/src/mail/test.rs"
  - "crates/soup_filter_projection/AGENTS.md"
  - "crates/soup_filter_projection/src/test.rs"
  - "crates/soup_filter_projection/src/wire.rs"
  - "docs/agent-guide/email.md"
  - "docs/development/android.md"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/api.rs"
  - "services/document_storage_service/src/api/graphql_soup.rs"
  - "services/document_storage_service/src/api/graphql_soup/websocket.rs"
  - "services/document_storage_service/src/api/graphql_soup/websocket/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/android_release_drift.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/android_release_drift/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/android_git_fetch.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/scripts/android_release_drift.sh"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/web_app_check_main/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): exclude spam and trash from all mail

[#9077](https://github.com/macro-inc/macro/pull/9077), merged 2026-10-31.

## Symptom

_not recorded_

## Root cause

All Mail's filtered query and cached previews included junk messages. Filtering trash after the page limit could shorten pages and hide older eligible mail.

## Fix

Use the shared mailbox facts for Gmail labels and Outlook folder state. A thread qualifies when it has a present message outside spam and trash; its preview comes from the latest such message. Filter before pagination and apply the same rule to cached previews and draft baselines.

Filtered and unfiltered All Mail share the dynamic builder's per-inbox ordered index scans. Timestamp writers retain provider drafts without received or sent dates. On synthetic PostgreSQL 14 inboxes with 50,000 threads each, warm first-page queries improved from 25–27 ms to about 6 ms; deep pages also took about 6 ms. Address-filtered pages remained around 200 ms with 5,000 matching threads. These are local measurements, not production latency estimates.

Mail cache profiles advance to v5/v6 so older spam-inclusive snapshots cannot establish current offline membership. The backend defaults to legacy v2 capsules and emits v5 only after explicit HTTP or WebSocket capability negotiation. This preserves older engines' durable draft admission. The frontend checks the installed native build independently of the OTA bundle; unknown builds retain v2. Deploy the backend and its CORS header support before the new frontend.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/worker/browser-test/mail-projection-capsules.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/mail-projection-harness.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/mail-projection.browser.e2e.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/mail-tabs.browser.e2e.ts`
- `apps/web/src/lib/queries/email/graphql/draft.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts`
- `apps/web/src/lib/service-clients/service-storage/mail-cache-profile.test.ts`
- `crates/email/src/outbound/email_pg_repo/dynamic/tests.rs`

## Prior art

_not recorded_
