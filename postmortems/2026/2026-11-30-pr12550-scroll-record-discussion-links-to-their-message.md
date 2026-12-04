---
pr: 12550
title: "fix(crm): scroll record Discussion links to their message"
date: 2026-11-30
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.test.tsx"
  - "apps/web/src/features/block-company/component/CompanyBlockAdapter.tsx"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.test.tsx"
  - "apps/web/src/features/block-contact/component/ContactBlockAdapter.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/stage-requirements.tsx"
  - "apps/web/src/features/crm/company-discussion-section.tsx"
  - "apps/web/src/features/crm/context/crm-context.tsx"
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/crm/crm-merged-record.test.ts"
  - "apps/web/src/features/crm/crm-merged-record.ts"
  - "apps/web/src/features/crm/crm-record-block.ts"
  - "apps/web/src/features/crm/discussion-sections.test.tsx"
  - "apps/web/src/features/crm/route-adapter.ts"
  - "apps/web/src/features/crm/views/company-detail.tsx"
  - "apps/web/src/features/crm/views/contact-detail.tsx"
  - "apps/web/src/features/crm/views/contact-discussion-section.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): scroll record Discussion links to their message

[#12550](https://github.com/macro-inc/macro/pull/12550), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

A link to a message in a person's or company's Discussion could highlight the message without scrolling to it:

- **Phone.** A Customers record link opens the record's own page, which never read the message from the link: the URL keeps it in the `crm-record` pane search, and the page only looked at in-memory navigation props and a bare `comment_id`. A merged record's old link lost the message the same way on its way to the record that stays.
- **Late pipeline cards.** When the messages rendered before the Pipelines cards above them, the message sat in view on a page still too short to scroll. The scroll counted it as arrived, then the cards pushed it below the fold. A merged record's old link hit this most, because the record that stays loads its cards fresh after the redirect, but a record's own link hits it too on a first visit.

## Fix

- **Phone:** `followRecordCommentLink` (`crm-record-block.ts`) gives the contact and company block adapters the rule the desktop Customers page already follows in `RecordContent`. The message an in-place open hands over, then each new `commentId:seek` in the `crm-record` search, becomes a `comment_id` navigation on the Discussion's params. The company phone sheet already opens itself at a targeted message.
- **A split that already shows the record that stays:** `useOpenMergedRecord` brought that split up without the message. It now writes the message to that pane's `crm-record` search with a new `seek` before bringing it up, as Customers' own merge redirect does for the pane it is in.
- **Layout:** the contact and company Discussion sections pass `EntityDiscussion`'s existing `scrollReady`, the hook a document's Discussion uses while its editor lays out, until the header has its record and the Pipelines card has answered. The new `CrmContext.createPipelineEntriesLoading` reads the card's own `CrmRecordPipelineEntries` query cache-first, as the Add to pipeline menu does, so it adds no request.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-company/component/CompanyBlockAdapter.test.tsx`
- `apps/web/src/features/block-contact/component/ContactBlockAdapter.test.tsx`
- `apps/web/src/features/crm/browser-test/stage-requirements.tsx`
- `apps/web/src/features/crm/crm-merged-record.test.ts`
- `apps/web/src/features/crm/discussion-sections.test.tsx`

## Prior art

_not recorded_
