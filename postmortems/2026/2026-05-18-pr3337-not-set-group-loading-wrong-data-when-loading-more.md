---
pr: 3337
title: "fix(soup): \"Not set\" group loading wrong data when loading more"
date: 2026-05-18
area: "soup"
crates: []
paths:
  - "js/app/packages/service-clients/service-storage/client.ts"
severity: user-facing
source: enriched
---

# fix(soup): "Not set" group loading wrong data when loading more

[#3337](https://github.com/macro-inc/macro/pull/3337), merged 2026-05-18.

## Symptom

Loading more results for an empty-string group key could fetch the wrong group.

## Root cause

`storageServiceClient` only serialized `group_key` when it was truthy, dropping the
empty string.

## Fix

`js/app/packages/service-clients/service-storage/client.ts` includes `group_key`
whenever it is non-nullish. An empty key is now sent as supplied.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
