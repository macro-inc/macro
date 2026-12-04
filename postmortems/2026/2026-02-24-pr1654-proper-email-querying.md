---
pr: 1654
title: "fix(soup): Proper email querying"
date: 2026-02-24
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/filters/inbox-query-filters.ts"
  - "js/app/packages/app/component/next-soup/search-utils.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-toolbar.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/settings/Inbox.tsx"
  - "rust/cloud-storage/email/fixtures/email_dynamic_query.sql"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/test.rs"
severity: user-facing
source: enriched
---

# fix(soup): Proper email querying

[#1654](https://github.com/macro-inc/macro/pull/1654), merged 2026-02-24.

## Symptom

The Other view could show email outside the inbox or with the wrong importance, and inbox results excluded drafts.

## Root cause

Soup requested `emailView: 'inbox'` only for the signal filter. The email repository's inbox query excluded draft messages.

## Fix

Set inbox mode for both signal and noise, and send `importance: false` for Other. Remove either view-managed importance value when clearing the toggle. The inbox query in `email_pg_repo/dynamic.rs` includes drafts.

## How it was found

_not recorded_

## Prevention

Updated `email/fixtures/email_dynamic_query.sql` and the drafts and important view assertions in `email/src/outbound/email_pg_repo/test.rs`.

## Prior art

- [#1568](https://github.com/macro-inc/macro/pull/1568): Changed how Soup builds queries for its entity pools.
