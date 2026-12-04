---
pr: 12151
title: "fix(crm): old links to merged records keep their tab and message"
date: 2026-11-25
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.test.tsx"
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.tsx"
  - "apps/web/src/features/block-company/definition.ts"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.test.tsx"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.tsx"
  - "apps/web/src/features/block-contact/definition.ts"
  - "apps/web/src/features/crm/crm-record-block.ts"
  - "apps/web/src/features/crm/crm-route.ts"
  - "apps/web/src/features/crm/route-adapter.test.tsx"
  - "apps/web/src/features/crm/route-adapter.ts"
  - "apps/web/src/features/crm/views/company-detail.tsx"
  - "apps/web/src/features/crm/views/contact-detail.tsx"
  - "apps/web/src/features/crm/views/record-detail.test.tsx"
  - "apps/web/src/lib/core/block.ts"
  - "apps/web/src/lib/core/component/ParamsProvider.tsx"
  - "apps/web/src/lib/core/internal/BlockLoader.test.tsx"
  - "apps/web/src/lib/core/internal/BlockLoader.tsx"
  - "apps/web/src/lib/core/internal/open-tracker.test.ts"
  - "apps/web/src/lib/core/internal/open-tracker.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): old links to merged records keep their tab and message

[#12151](https://github.com/macro-inc/macro/pull/12151), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

An old link to a merged company or contact opens the record it went into, but two things still went wrong on the way:

- A link that named a tab (`/app/companies/contact/<old id>/tasks`, `/app/companies/company/<old id>/team`) or a Discussion message landed on the record that stays on Overview, with no message. The Customers route and the record blocks moved to the survivor with only its type and id.
- On a phone, a merged contact's old link recorded the visit under the old id. The history check answered 401, which the client treats as an expired session: it refreshed the token, retried, and got 401 again. Companies did the same.

## Fix

- **The tab and the Discussion message follow the move**, for companies and contacts. The Customers route keeps the route's section and its message target, under a new seek so the survivor's Discussion scrolls to the message. The company and contact blocks (desktop splits and the touch record pages) hand the survivor their section, through the new entry's state, and the message they show, as a prop the new block navigates its params to.
- **A record block's visit is recorded under the id its read answers with.** The company and contact blocks set a new block option, `openHistoryFromView`: `BlockLoader` no longer writes their history row as they mount, and still sends the page view and `open_entity` as before. The record view writes the row once its read answers for the id it shows, now inside its own block too (`createOpenTracker(..., { ownBlock: true })`). A merged record's old id is never posted; the page it moves to records the visit.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-company/component/CompanyBlockAdapter.test.tsx`
- `apps/web/src/features/block-contact/component/ContactBlockAdapter.test.tsx`
- `apps/web/src/features/crm/route-adapter.test.tsx`
- `apps/web/src/features/crm/views/record-detail.test.tsx`
- `apps/web/src/lib/core/internal/BlockLoader.test.tsx`
- `apps/web/src/lib/core/internal/open-tracker.test.ts`

## Prior art

_not recorded_
