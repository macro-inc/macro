---
pr: 13323
title: "fix(crm): tell same-named records apart in merge review and Activity"
date: 2026-12-04
area: "crm"
crates:
  - "crm"
  - "docs"
  - "sdk"
  - "web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/activity/components/activity-timeline-row.tsx"
  - "apps/web/src/features/activity/views/entity-activity-section.tsx"
  - "apps/web/src/features/crm/browser-test/merge-activity.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/merge-activity.html"
  - "apps/web/src/features/crm/browser-test/merge-activity.tsx"
  - "apps/web/src/features/crm/browser-test/merge-review.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/merge-review.tsx"
  - "apps/web/src/features/crm/core/merge.ts"
  - "apps/web/src/features/crm/crm-merge-dialog.tsx"
  - "apps/web/src/features/crm/views/merge-dialog.test.tsx"
  - "apps/web/src/features/crm/views/merge-dialog.tsx"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/mergedRecord.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/mergedRecordLabel.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/crm/src/domain/record_merge.rs"
  - "crates/crm/src/domain/record_merge/plan.rs"
  - "crates/crm/src/domain/record_merge/test.rs"
  - "crates/crm/src/outbound/companies_repo/test/record_merge.rs"
  - "crates/crm/src/outbound/record_merge.rs"
  - "docs/agent-guide/crm.md"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "postmortems/2026/2026-12-04-pr13323-tell-same-named-records-apart-in-merge-review-and-activity.md"
severity: user-facing
source: written
---

# fix(crm): tell same-named records apart in merge review and Activity

[#13323](https://github.com/macro-inc/macro/pull/13323), merged 2026-12-04.

## Symptom

Merging two people or companies with the same name showed the same name twice
in the merge review (its summary, sections, dropped values and the people a
company merge lists) and in the toast after it. In a person's Activity, the
merge entry and its dropped values cut off the address that told them apart.

## Root cause

Only the Activity entry's text, written on the server, added the detail that
tells namesakes apart (#13289). The review preview sent bare names, and the
dialog and toast had nothing else to show. The timeline row truncated every
action to one line, so the longer merge text lost its tail.

## Fix

The preview's `survivor` and `sources` carry an optional `label` built by the
same rule as the Activity entry (first detail no namesake shares: a person's
primary address, then company; a company's domain), sent only when it differs
from the name. The dialog and toast name records with `label ?? name`, and the
Activity row lets a merge entry and its dropped values wrap.

## How it was found

Using the merge review on records with matching names.

## Prevention

Rust tests check that labels are sent only for namesakes, for people and
companies. The merge-review and merge-activity browser tests, at desktop and
phone width, fail without the change: they read the review's labels, the toast
text, and whether the Activity entry and dropped value are clipped.

## Prior art

- [#13289](https://github.com/macro-inc/macro/pull/13289) postmortems/2026/2026-12-03-pr13289-show-a-person-s-merges-in-activity-telling.md: added the tie-breaker for Activity only; this reuses it for the review and toast.
