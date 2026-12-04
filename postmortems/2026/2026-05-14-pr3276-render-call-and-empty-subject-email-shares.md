---
pr: 3276
title: "fix(channel): render call and empty-subject email shares correctly"
date: 2026-05-14
area: "channel"
crates: []
paths:
  - "js/app/packages/block-email/definition.ts"
  - "js/app/packages/channel/Attachments/attachment-utils.ts"
  - "js/app/packages/core/component/ForwardToChannel.tsx"
  - "js/app/packages/service-clients/service-storage/client.ts"
severity: user-facing
source: enriched
---

# fix(channel): render call and empty-subject email shares correctly

[#3276](https://github.com/macro-inc/macro/pull/3276), merged 2026-05-14.

## Symptom

Shared calls appeared as Deleted and email shares without subjects showed Unknown Filename.

## Root cause

`stringToItemType` omitted `call`, the channel attachment filter did not collect call IDs, and the email block had no default filename.

## Fix

Recognize calls in `service-storage/client.ts` and collect call IDs in `attachment-utils.ts`. Set the email block's fallback filename to `[No subject]`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
