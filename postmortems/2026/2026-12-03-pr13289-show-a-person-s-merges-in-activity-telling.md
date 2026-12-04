---
pr: 13289
title: "fix(crm): show a person's merges in Activity, telling namesakes apart"
date: 2026-12-03
area: "crm"
crates:
  - "activity"
  - "crm"
  - "docs"
  - "web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/activity/queries/entity-query.test.ts"
  - "apps/web/src/features/activity/queries/entity-query.ts"
  - "apps/web/src/features/crm/queries/pipeline-entries.ts"
  - "apps/web/src/features/crm/views/contact-detail.tsx"
  - "apps/web/src/lib/queries/soup/graphql/entity-input.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/entity-input.ts"
  - "crates/activity/src/domain/models.rs"
  - "crates/crm/src/domain/record_merge/plan.rs"
  - "crates/crm/src/domain/record_merge/test.rs"
  - "crates/crm/src/outbound/companies_repo/test/record_merge.rs"
  - "crates/crm/src/outbound/record_merge.rs"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): show a person's merges in Activity, telling namesakes apart

[#13289](https://github.com/macro-inc/macro/pull/13289), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A merge of people writes a `record_merged` Activity entry on the person kept, but a person's page had no Activity section, so nothing on the page showed that the merge happened. Companies show theirs.

The entry also names the records merged in by name alone ("merged Robin Okafor into this"). When the person merged in had the same name as the one kept, which is the usual duplicate, or as another person merged in, the entry couldn't say who was who.

## Fix

- The person page mounts the CRM Activity section, as the company page does. The section's query looks up one entity through Soup; contacts join Soup only through their opt-in `crmContactFilter`, so the shared lookup by entity type returned no input for them and the section stayed paused. A one-contact Soup input now sits beside that lookup.
- The merge names the records merged in when it commits. A name that the record kept or another merged record shares gets the first detail none of them shares, in parentheses: a person's primary address, then their company; a company's primary domain. For example "Robin Okafor (r.okafor@example.com)", or "Robin Okafor (Harbor Ltd)" when the two share the address, as people merged with their companies do. A name nothing tells apart stays as it is.

The label is decided on the server and stored in the entry's existing `name`. There is no new GraphQL field, so a web build that deploys before the service still works, and entries written before this change keep their plain names.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/activity/queries/entity-query.test.ts`
- `apps/web/src/lib/queries/soup/graphql/entity-input.test.ts`

## Prior art

_not recorded_
