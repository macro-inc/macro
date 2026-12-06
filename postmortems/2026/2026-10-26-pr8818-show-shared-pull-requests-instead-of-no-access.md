---
pr: 8818
title: "fix(channels): show shared pull requests instead of no access"
date: 2026-10-26
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pr/component/PullRequestAttachment.test.tsx"
  - "apps/web/src/features/block-pr/component/PullRequestAttachment.tsx"
  - "apps/web/src/features/channel/Message/Attachments.test.tsx"
  - "apps/web/src/features/channel/Message/Attachments.tsx"
  - "apps/web/src/lib/service-clients/service-storage/itemType.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/itemType.ts"
severity: user-facing
source: enriched
---

# fix(channels): show shared pull requests instead of no access

[#8818](https://github.com/macro-inc/macro/pull/8818), merged 2026-10-26.

## Symptom

A pull request shared into a channel showed “No Access” in the attachment pill, even though mentioning the same pull request displayed it.

## Root cause

Channel message attachments used generic `ItemPreview`, which did not load foreign entity records.

## Fix

Recognize both foreign item type spellings in `service-storage/itemType.ts`. Route those attachments to `PullRequestAttachment`, which loads the pull request and uses the mention presentation.

## How it was found

_not recorded_

## Prevention

Add coverage in `PullRequestAttachment.test.tsx`, `features/channel/Message/Attachments.test.tsx`, and `service-storage/itemType.test.ts`.

## Prior art

None found.
