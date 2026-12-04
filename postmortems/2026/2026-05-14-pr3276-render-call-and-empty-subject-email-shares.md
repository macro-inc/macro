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
source: backfilled
---

# fix(channel): render call and empty-subject email shares correctly

[#3276](https://github.com/macro-inc/macro/pull/3276), merged 2026-05-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Call shares rendered as "Deleted" because `stringToItemType` returned `undefined` for `'call'`; added the case in both the inline message renderer and the channel Attachments-tab filter builder. Empty-subject email shares rendered as "Unknown Filename" because the email block had no `defaultFilename`; added `'[No subject]'` to match the email viewer.

Follow-up for the underlying type-safety drift (16 distinct `entity_type` values on dev, 102 rows still rendering as Deleted): macro task `019e27ab-6fb9-733f-9105-78b0b68120b1`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
