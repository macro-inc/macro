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
source: enriched
---

# fix(crm): show a person's merges in Activity, telling namesakes apart

[#13289](https://github.com/macro-inc/macro/pull/13289), merged 2026-12-03.

## Symptom

A CRM person's detail page did not show merge activity. Existing merge entries could also be ambiguous when the merged records had the same name.

## Root cause

`ContactContent` did not mount the Activity panel, and the shared entity query lacked the opt-in Soup input for contacts. Merge activity used names alone.

## Fix

`contact-detail.tsx` mounts the Activity panel, and `entity-query.ts` uses `buildGraphqlCrmContactSoupInput` for the focused contact. The CRM merge code adds distinguishing recipient-record details to its activity text.

## How it was found

_not recorded_

## Prevention

`entity-query.test.ts` and `entity-input.test.ts` cover the contact lookup. The CRM domain and repository record merge tests cover the activity entry.

## Prior art

None found.
