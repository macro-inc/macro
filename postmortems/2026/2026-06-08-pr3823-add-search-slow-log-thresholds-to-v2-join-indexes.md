---
pr: 3823
title: "fix(opensearch): add search slow-log thresholds to v2 join indexes"
date: 2026-06-08
area: "opensearch"
crates: []
paths:
  - "infra/stacks/opensearch/helpers/constants.ts"
  - "infra/stacks/opensearch/helpers/scripts/configure_slow_logs.ts"
  - "infra/stacks/opensearch/helpers/scripts/create_call_records_v2.ts"
  - "infra/stacks/opensearch/helpers/scripts/create_chats_v2.ts"
  - "infra/stacks/opensearch/helpers/scripts/create_documents_v2.ts"
severity: internal
source: enriched
---

# fix(opensearch): add search slow-log thresholds to v2 join indexes

[#3823](https://github.com/macro-inc/macro/pull/3823), merged 2026-06-08.

## Symptom

Slow logs did not show search latency for the production v2 document, chat, and call recording indices.

## Root cause

The v2 creation scripts omitted slow-log thresholds, while `configure_slow_logs.ts` updated only indices that existed when it ran.

## Fix

`infra/stacks/opensearch/helpers/constants.ts` defines shared thresholds, and the three v2 creation scripts include them in index settings. `configure_slow_logs.ts` applies the same thresholds to existing indices. Query and fetch phases log at 300 ms for info and 1 second for warnings.

## How it was found

_not recorded_

## Prevention

New and existing index configuration paths use the same query and fetch thresholds.

## Prior art

None found.
