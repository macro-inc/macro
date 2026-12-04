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
source: backfilled
---

# fix(soup): Proper email querying

[#1654](https://github.com/macro-inc/macro/pull/1654), merged 2026-02-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes email querying so that the Inbox (signal) and Other (noise) soup views are properly driven by backend query parameters instead of incomplete client-side logic.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
