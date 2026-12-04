---
pr: 3423
title: "fix(search): use icu_folding for channel content analyzer"
date: 2026-05-20
area: "search"
crates: []
paths:
  - "infra/stacks/opensearch/helpers/constants.ts"
  - "infra/stacks/opensearch/helpers/scripts/create_indices.ts"
severity: internal
source: backfilled
---

# fix(search): use icu_folding for channel content analyzer

[#3423](https://github.com/macro-inc/macro/pull/3423), merged 2026-05-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Channel content search treats `'` (U+0027) and `’` (U+2019) as distinct tokens because the `standard` analyzer keeps the original codepoint inside the contraction token. A message indexed with smart quotes ("can’t") can't be found by a keyboard query ("can't"). Swap the content analyzer to a custom one that runs `icu_folding`, which folds U+2019 → U+0027 (and applies case folding) at both index and query time.

Rollout (per `infra/stacks/opensearch/helpers/README.md`):

```sh
cd infra/stacks/opensearch/helpers
DRY_RUN=false bun scripts/create_indices.ts                          # create channels_v2 with new mapping
bun scripts/reindex_with_alias_swap.ts channels channels_v2          # dry-run, review
DRY_RUN=false bun scripts/reindex_with_alias_swap.ts channels channels_v2
# backfill the reindex write window via search_processing_service
DRY_RUN=false bun scripts/delete_indices.ts channels_v1              # after a few hours of healthy traffic
```

Doesn't change the case of "ai cant" matching "ai can't" — that needs an apostrophe-stripping char_filter, which can be a follow-up if it comes up.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
