---
pr: 499
title: "fix: email attachment pills only create a single macro entity"
date: 2025-12-09
area: "repo"
crates: []
paths:
  - "js/app/packages/block-email/component/AttachmentPill.tsx"
  - "js/app/packages/block-email/component/MessageContainer.tsx"
  - "js/app/packages/service-clients/service-email/client.ts"
severity: user-facing
source: enriched
---

# fix: email attachment pills only create a single macro entity

[#499](https://github.com/macro-inc/macro/pull/499), merged 2025-12-09.

## Symptom

Opening an attachment multiple times could create multiple documents for the same attachment.

## Root cause

`EmailAttachmentPill` downloaded and uploaded the attachment on every click, using the ID of that new upload to open its split.

## Fix

`AttachmentPill.tsx` delegates clicks to `MessageContainer.tsx`. The container requests an attachment document ID through `getOrCreateAttachmentDocumentId` and opens the document returned by that endpoint.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
