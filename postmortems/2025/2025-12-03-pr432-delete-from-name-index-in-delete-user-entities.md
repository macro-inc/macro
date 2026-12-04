---
pr: 432
title: "fix(opensearch): Delete from name index in delete_user_entities helper"
date: 2025-12-03
area: "opensearch"
crates: []
paths:
  - "infra/stacks/opensearch/helpers/scripts/delete_user_entities.ts"
severity: internal
source: enriched
---

# fix(opensearch): Delete from name index in delete_user_entities helper

[#432](https://github.com/macro-inc/macro/pull/432), merged 2025-12-03.

## Symptom

Running the user-entity cleanup left matching entries in the OpenSearch names index.

## Root cause

`deleteUserData` in `delete_user_entities.ts` deleted from each entity index and skipped the rest of the iteration when that index had no matches. It had no cleanup for `NAMES_INDEX`.

## Fix

`deleteUserData` now checks the names index for the same user ID and entity type even when the entity index is empty. It deletes matching name entries with a refresh so stale names are removed from the index.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
