---
pr: 1354
title: "fix(crm): offer people who share an address in Merge with…"
date: 2026-12-13
area: "crm"
crates:
  - "crm_core"
  - "crm_outbound"
  - "crm_inbound"
  - "document_storage_service"
  - "account_manager_scope"
  - "soup_core"
  - "complete_graph"
  - "apps/web"
  - "packages/sdk"
paths:
  - ".sqlx/query-1ea919753e4c16ccd5070b5f99cb4836a1e92b54638c9db6058073445b81789d.json"
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/context/crm-context.tsx"
  - "apps/web/src/features/crm/core/merge.ts"
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/crm/queries/contacts.ts"
  - "apps/web/src/features/crm/queries/keys.ts"
  - "apps/web/src/features/crm/record-adapter.ts"
  - "apps/web/src/features/crm/views/merge-dialog.test.tsx"
  - "apps/web/src/features/crm/views/merge-dialog.tsx"
  - "apps/web/src/lib/service-clients/service-storage/client.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/contactSharingAddressResponse.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/contactsSharingAddressesResponse.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/otherCompanyPerson.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/databases/crm/core/src/companies_repo.rs"
  - "crates/databases/crm/core/src/model.rs"
  - "crates/databases/crm/core/src/record_merge.rs"
  - "crates/databases/crm/core/src/record_merge/plan.rs"
  - "crates/databases/crm/core/src/record_merge/test.rs"
  - "crates/databases/crm/core/src/service.rs"
  - "crates/databases/crm/core/src/service/test.rs"
  - "crates/databases/crm/inbound/src/axum_extractors/test.rs"
  - "crates/databases/crm/inbound/src/axum_router.rs"
  - "crates/databases/crm/inbound/src/axum_router/list_contacts_sharing_addresses.rs"
  - "crates/databases/crm/outbound/src/companies_repo.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/list_contacts_sharing_addresses.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/record_merge.rs"
  - "crates/databases/crm/outbound/src/record_merge.rs"
  - "crates/graphql/complete_graph/src/schema/test/crm_record/archived_company/fakes.rs"
  - "crates/search/soup/soup/core/src/service/tests/crm_association.rs"
  - "crates/types/models/account_manager_scope/src/catalog.rs"
  - "docs/agent-guide/crm.md"
  - "packages/sdk/generated/storage/index.ts"
  - "packages/sdk/generated/storage/sdk.gen.ts"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/coverage/skipped.ts"
  - "postmortems/2026/2026-12-13-pr1354-offer-people-who-share-an-address-in-merge-with.md"
  - "services/document_storage_service/src/api/swagger.rs"
severity: user-facing
source: written
---

# fix(crm): offer people who share an address in Merge with…

[#1354](https://github.com/macro-inc/macro-internal/pull/1354).

## Symptom

Two people holding the same primary email address, for example one person
entered under two companies, could never be picked together to merge. The
People list showed only one of them, so the selection couldn't hold both, and
**Merge with…** and its search never offered the other. Separately, the
review's line for a person leaving a company told them apart by that same
company, as in "Lee (Beta) leaves Beta", when they had no address.

## Root cause

The People list keeps one person per primary address on purpose (#7521):
`contact_listing/candidates.sql` ranks people by
`PARTITION BY COALESCE(LOWER(BTRIM(ct.email)), ct.id::text)` and lists rank 1.
The merge picker reads the same listing through Quick Access and the
GraphQL people search, so it inherited the collapse. The search hook's comment
claimed the opposite ("no address deduplication"), which is how the gap went
unnoticed when people merges came in. The company merge already finds people
by any shared address (`same_address_groups`), but nothing did that for a
merge started from a person.

The leaves line reused each merged record's told-apart label, whose details
are a person's primary address and then their company. With no address, the
company became the detail, and the line names the company already.

## Fix

A new team-scoped lookup, `GET /crm/contacts/{contact_id}/same-address`,
returns the other people the caller may see who hold any of a person's
addresses, primary or further, without archives, at most 50, under a
statement timeout, with the addresses they share. **Merge with…** for a person
lists them first, keeps those that match while a search is typed (the shared
address included), and shows each one's address and company. The lookup only
adds to the picker: a failure lists nobody more.
The People list keeps its one row per address. The review's leaving people
now carry their own `label`, told apart by the same rule as the merged
records but never by the company they leave; older servers omit it and the
client falls back to the old name.

## How it was found

A dev walk of the people merge across companies: the walk could select only
one of two same-address people and had to merge them through Ask Macro.

## Prevention

DB tests for the lookup (any address counts, the person themselves and
archived, private and other-team people are left out). A unit test and a DB
test for the leaving person's name. Dialog tests that fail on the old dialog:
the picker lists the other holder of the address first, and the leaves line
reads "Pat Lee leaves Beta".

## Prior art

- #7521 introduced the People list's one person per primary address on
  purpose; this fix leaves it in place and adds a separate merge path.
- #417 (`2025-12-02-pr417-clean-duped-people-listings.md`) kept the address
  deduplication in listings intentional.
- #11525: a picker deduplicating by address hid namesakes, the same failure
  mode in another picker.
- #12221 made merge pickers team-scoped with search paging; the new lookup
  keeps the team scope.
- #12809 added the company merge's "People in more than one of these
  companies" groups by any shared address, the precedent the picker follows.
- #13323 (`2026-12-04-pr13323-tell-same-named-records-apart-in-merge-review-and-activity.md`)
  introduced told-apart labels; the leaving-person name reuses that rule.
- #13289 uses the same rule for Activity entries; Activity is unchanged.
- #13278 added archived-person restore rows to the review; archived people
  stay out of the picker as before.
