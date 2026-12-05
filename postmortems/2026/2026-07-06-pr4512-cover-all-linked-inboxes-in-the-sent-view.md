---
pr: 4512
title: "fix(email): cover all linked inboxes in the sent view"
date: 2026-07-06
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/soup-filter-presets.ts"
  - "js/app/packages/app/component/next-soup/filters/filter-store/compile.test.ts"
  - "js/app/packages/app/component/next-soup/filters/filter-store/compile.ts"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/use-filter-refinements.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-tabs.tsx"
  - "js/app/packages/app/component/split-layout/componentRegistry.tsx"
  - "rust/cloud-storage/email/fixtures/email_dynamic_query.sql"
  - "rust/cloud-storage/email/fixtures/email_dynamic_query_multi_inbox.sql"
  - "rust/cloud-storage/email/fixtures/email_importance_pagination.sql"
  - "rust/cloud-storage/email/fixtures/email_labels.sql"
  - "rust/cloud-storage/email/fixtures/email_thread_labels.sql"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/query.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/tests.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/preview.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/preview_views.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/preview_views/sent.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/test/dynamic_query.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/test/preview.rs"
  - "rust/cloud-storage/macro_db_client/migrations/20260706160211_email_threads_sent_view_id_tiebreak.sql"
  - "rust/cloud-storage/macro_db_client/migrations/20260706160302_drop_old_email_threads_sent_view_index.sql"
severity: user-facing
source: enriched
---

# fix(email): cover all linked inboxes in the sent view

[#4512](https://github.com/macro-inc/macro/pull/4512), merged 2026-07-06.

## Symptom

The Sent view could omit mail from secondary inboxes or return no results. Querying multiple inboxes also required sorting a large candidate set.

## Root cause

The Sent preset filtered on the primary sender, and without that filter the compiler treated email as untargeted. The multi-link query fetched and sorted candidates across all links.

## Fix

Send only the Sent view from the preset and count it as an email target. Use the dynamic query with bounded ordered scans per link for non-team multi-inbox requests and add an index aligned with the Sent cursor.

## How it was found

The PR body records an EXPLAIN for the slow two-inbox query.

## Prevention

Cover filter compilation in `filter-store/compile.test.ts`, scan selection in `email_pg_repo/dynamic/tests.rs`, and multi-inbox results and cursor pagination in `email_pg_repo/test/dynamic_query.rs` and `preview.rs`.

## Prior art

None found.
