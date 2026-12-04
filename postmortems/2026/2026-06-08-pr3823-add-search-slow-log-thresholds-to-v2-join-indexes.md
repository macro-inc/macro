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
source: backfilled
---

# fix(opensearch): add search slow-log thresholds to v2 join indexes

[#3823](https://github.com/macro-inc/macro/pull/3823), merged 2026-06-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The v2 join indexes (documents_v2/chats_v2/call_records_v2) were created without slow-log thresholds, and configure_slow_logs.ts only ever applied settings to indices that already existed when it ran — so no prod index currently has any slow-log threshold set, leaving the has_child + inner_hits read path's latency invisible to slow logs. This bakes a shared SLOWLOG_SETTINGS into index creation and lowers the threshold to 300ms info / 1s warn (query + fetch, since inner_hits cost lands in the fetch phase).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
