---
pr: 2534
title: "fix(search): filter noise emails from search results"
date: 2026-04-13
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/soup-filter-presets.ts"
  - "js/app/packages/app/component/next-soup/filters/query-filters.ts"
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/search-filter-controls.tsx"
  - "rust/cloud-storage/email_contact_search/.sqlx/query-e810dc79f4e3314d1879335813476bb5fbbd9217eda4c91f37a38eda6aec3a4e.json"
  - "rust/cloud-storage/email_contact_search/.sqlx/query-eae7fe5dd206f2147ef8f9e7c38c3dd2cc18f500c92b8912c8ba1376fc302d16.json"
  - "rust/cloud-storage/email_contact_search/src/lib.rs"
  - "rust/cloud-storage/email_contact_search/src/test.rs"
  - "rust/cloud-storage/name_search/.sqlx/query-0e403c8b2157afd77299829b8cdf94755523a26b5434b639bb8e42ecfa0441f2.json"
  - "rust/cloud-storage/name_search/.sqlx/query-2a2aeff74152cf2eaec9f76d9d6793697687c7ec622074bed484fd62fbd8fd57.json"
  - "rust/cloud-storage/name_search/src/email.rs"
  - "rust/cloud-storage/name_search/src/email/test.rs"
  - "rust/cloud-storage/name_search/src/lib.rs"
  - "rust/cloud-storage/search_service/src/api/search/simple/simple_email.rs"
  - "rust/cloud-storage/search_service/src/api/search/simple/simple_unified.rs"
severity: user-facing
source: enriched
---

# fix(search): filter noise emails from search results

[#2534](https://github.com/macro-inc/macro/pull/2534), merged 2026-04-13.

## Symptom

Newsletters and other noise appeared in default search results. Name and contact searches could return noise even with an importance filter.

## Root cause

`name_search/src/email.rs` and `email_contact_search/src/lib.rs` did not apply the importance option that content search used. Default frontend search filters omitted it.

## Fix

The PostgreSQL name and contact search paths apply the importance filter to thread labels. The UI defaults to signal and offers Signal, Noise, and All in the Email index, caching the choice across index switches.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/email_contact_search/src/test.rs` and `rust/cloud-storage/name_search/src/email/test.rs` update search coverage for the importance parameter.

## Prior art

- [#1975](https://github.com/macro-inc/macro/pull/1975): Earlier fix for how the inbox applies email importance filtering.
