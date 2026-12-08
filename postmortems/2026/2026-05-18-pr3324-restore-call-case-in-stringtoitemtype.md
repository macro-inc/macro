---
pr: 3324
title: "fix(channel): restore call case in stringToItemType"
date: 2026-05-18
area: "channel"
crates: []
paths:
  - "js/app/packages/service-clients/service-storage/client.ts"
severity: user-facing
source: enriched
---

# fix(channel): restore call case in stringToItemType

[#3324](https://github.com/macro-inc/macro/pull/3324), merged 2026-05-18.

## Symptom

Shared call attachments appeared deleted.

## Root cause

`stringToItemType` in `js/app/packages/service-clients/service-storage/client.ts` returned undefined for `call`, so the Soup query filtered the attachments out.

## Fix

`stringToItemType` restores the `call` case. The attachments keep their valid item type and can participate in the Soup query.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3164](https://github.com/macro-inc/macro/pull/3164): Removed the call type case.
- [#3276](https://github.com/macro-inc/macro/pull/3276): Earlier fix for shared calls.
