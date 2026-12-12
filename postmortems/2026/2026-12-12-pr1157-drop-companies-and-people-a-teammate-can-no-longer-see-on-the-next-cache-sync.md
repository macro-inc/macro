---
pr: 1157
title: "fix(crm): drop companies and people a teammate can no longer see on the next cache sync"
date: 2026-12-12
area: "crm"
crates:
  - "web"
  - "crm_core"
  - "crm_outbound"
  - "graphql_soup"
  - "soup_sync_stream"
  - "soup_core"
  - "backend_integration_tests"
paths:
  - "apps/web/src/lib/queries/soup/sync/lane-order.ts"
  - "apps/web/src/lib/queries/soup/sync/lane-status.test.ts"
  - "crates/databases/crm/core/src/contact_listing.rs"
  - "crates/databases/crm/core/src/service.rs"
  - "crates/databases/crm/core/src/service/test.rs"
  - "crates/databases/crm/outbound/src/companies_repo.rs"
  - "crates/databases/crm/outbound/src/companies_repo/contact_listing.rs"
  - "crates/databases/crm/outbound/src/companies_repo/contact_listing/membership_candidates.sql"
  - "crates/databases/crm/outbound/src/companies_repo/contact_listing/membership_page.sql"
  - "crates/databases/crm/outbound/src/companies_repo/test/list_contacts_for_soup.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/set_contact_linkedin.rs"
  - "crates/graphql/graphql_soup/src/lane_list.rs"
  - "crates/graphql/graphql_soup/src/lane_list/test.rs"
  - "crates/graphql/graphql_soup/src/resolvers.rs"
  - "crates/graphql/soup_sync_stream/src/catalog.rs"
  - "crates/graphql/soup_sync_stream/src/catalog/test.rs"
  - "crates/graphql/soup_sync_stream/src/catalog/test/expected_lanes.json"
  - "crates/search/soup/soup/core/src/models.rs"
  - "crates/search/soup/soup/core/src/models/contact_listing.rs"
  - "crates/search/soup/soup/core/src/models/test.rs"
  - "crates/search/soup/soup/core/src/models/test/contact_listing.rs"
  - "crates/search/soup/soup/core/src/ports.rs"
  - "crates/search/soup/soup/core/src/service.rs"
  - "crates/testing/backend_integration_tests/tests/crm/http/member_access.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "docs/architecture/streamed-cache-sync.md"
  - "postmortems/2026/2026-12-12-pr1157-drop-companies-and-people-a-teammate-can-no-longer-see-on-the-next-cache-sync.md"
severity: user-facing
source: written
---

# fix(crm): drop companies and people a teammate can no longer see on the next cache sync

[#1157](https://github.com/macro-inc/macro-internal/pull/1157).

## Symptom

A company or person made private, archived or merged away stayed in a teammate's search results and pickers when their client had missed the realtime removal (offline, asleep, reconnecting, or a failed delivery).

## Root cause

CRM records left a teammate's local cache only through the realtime Soup removal. Unlike documents, which have `documents-ids`, no sync lane listed a member's CRM records, so nothing deleted the ones the server no longer showed them. CRM companies also rode the mixed `core-rest` lane, which a membership listing cannot be authoritative for.

## Fix

CRM companies get their own `crm-companies` lane, and the first pass gains `crm-companies-ids` and `crm-contacts-ids`. These list with their hydrate lanes' filters in first-interaction order, which only moves earlier, so a newest-first scan misses nothing. The contact listing has a membership shape without the list-only joins and arrays. Only lane-list reads may read up to 5,000 contacts per statement, so the listing and the existing contact lane stop re-reading the team's whole set once per 500 people.

## How it was found

While finishing realtime removal for private records (#982): the CRM privacy doc noted that no sync lane reconciled CRM membership.

## Prevention

- A catalog test requires every refetching membership listing to select exactly what its scope lanes hydrate.
- A repository test checks that the membership shape lists the same records in the same order as a page, for every timestamp sort.
- Tests pin the 500/5,000 bound to the lane-list path and the metadata-only selection rule.

## Prior art

- [#13038](https://github.com/macro-inc/macro/pull/13038): Soup realtime removes documents and projects from people who lose access. `documents-ids` backs it up for clients that miss it; this adds the same backstop for CRM.
- [#982](https://github.com/macro-inc/macro-internal/pull/982) and [#553](https://github.com/macro-inc/macro-internal/pull/553): teammates' open views and lists follow a record made private, archived or restored, over realtime only.
- [#12526](https://github.com/macro-inc/macro/pull/12526): cached search drops items deleted elsewhere. Search and pickers read the cache, so a cache reconcile fixes them.
- [#8834](https://github.com/macro-inc/macro/pull/8834): added the CRM contact lane that the new listing scopes.
- 4fc7fb102d5, f0eb86b0a56 and 5264010b35f: a membership listing refetches a record its scope lacks, says whether it may, and skips records created during the stream. The CRM scopes refetch.
- d9b99b788eb: lanes record members only where a listing reads them. The CRM lanes now do.
- 272ee5d72cf: an edit fence keeps a record restored mid-stream that a listing omits.
- ab36bb15265: the one `SoupSyncIds` document every membership listing uses.
