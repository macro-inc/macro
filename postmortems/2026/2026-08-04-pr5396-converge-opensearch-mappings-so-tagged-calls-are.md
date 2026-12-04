---
pr: 5396
title: "fix(search): converge OpenSearch mappings so tagged calls are searchable"
date: 2026-08-04
area: "search"
crates: []
paths:
  - "infra/stacks/opensearch/helpers/README.md"
  - "infra/stacks/opensearch/helpers/package.json"
  - "infra/stacks/opensearch/helpers/scripts/add_properties_field.ts"
  - "infra/stacks/opensearch/helpers/scripts/create_indices.test.ts"
  - "infra/stacks/opensearch/helpers/scripts/create_indices.ts"
  - "infra/stacks/opensearch/helpers/scripts/verify_mappings.ts"
severity: internal
source: backfilled
---

# fix(search): converge OpenSearch mappings so tagged calls are searchable

[#5396](https://github.com/macro-inc/macro/pull/5396), merged 2026-08-04.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`call_records_v2` predates the nested `properties` and `name` fields that [#4703](https://github.com/macro-inc/macro/pull/4703) added to its body, and `create_indices.ts` only created missing indices — so with `dynamic: 'false'` the indexer wrote both fields and OpenSearch dropped them, leaving tag filters on calls matching nothing and call name search dead.

`create_indices.ts` now diffs each in-code body against the live mapping and additively adds missing fields, comparing presence only (OpenSearch normalizes mappings, so parameter diffs would report drift forever) and reporting type conflicts for the reindex runbook instead of rewriting them; `INDEX=<alias>` scopes a run, which prod needs while `emails` sits on `emails_v1`. Mapping applied and calls backfilled on dev and prod — the reported "hello" + `standup` query now returns 17 calls.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `infra/stacks/opensearch/helpers/scripts/create_indices.test.ts`

## Prior art

_not recorded_
