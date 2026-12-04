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
source: enriched
---

# fix(search): converge OpenSearch mappings so tagged calls are searchable

[#5396](https://github.com/macro-inc/macro/pull/5396), merged 2026-08-04.

## Symptom

Tag filters and name search returned no results for indexed calls.

## Root cause

Existing call indices lacked fields the indexer wrote, and `create_indices.ts` only created missing indices. With dynamic mapping disabled, OpenSearch did not index those fields.

## Fix

Have `infra/stacks/opensearch/helpers/scripts/create_indices.ts` add missing mapping fields and report type conflicts. Add `verify_mappings.ts` so deployment preparation can check that declared fields are present.

## How it was found

The PR body records an affected search and its results after the mapping update and backfill.

## Prevention

Add mapping convergence tests in `infra/stacks/opensearch/helpers/scripts/create_indices.test.ts`.

## Prior art

- [#4703](https://github.com/macro-inc/macro/pull/4703): added the call name and properties to the declared index body.
