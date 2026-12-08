---
pr: 6495
title: "fix(search): prevent accidental agent index creation"
date: 2026-09-17
area: "search"
crates:
  - "opensearch_client"
  - "search_processing_service"
paths:
  - "crates/opensearch_client/src/upsert/agent_session.rs"
  - "crates/opensearch_client/src/upsert/agent_session/test.rs"
  - "infra/stacks/opensearch/helpers/README.md"
  - "services/search_processing_service/README.md"
severity: user-facing
source: enriched
---

# fix(search): prevent accidental agent index creation

[#6495](https://github.com/macro-inc/macro/pull/6495), merged 2026-09-17.

## Symptom

Agent session indexing could create a physical index in place of the missing alias and then fail to index child records.

## Root cause

`reconcile_agent_session` let normal parent and bulk writes proceed without requiring an alias. The resulting automatic mapping lacked the parent-child relation.

## Fix

`opensearch_client/src/upsert/agent_session.rs` sets `require_alias` on parent and bulk requests unless there is an explicit index override. A missing alias now fails the write instead of creating an incorrectly mapped index.

## How it was found

A local OpenSearch check confirmed that a missing alias rejected the write without creating an index.

## Prevention

`crates/opensearch_client/src/upsert/agent_session/test.rs` captures parent and bulk HTTP requests to verify alias enforcement and explicit overrides.

## Prior art

- [#6376](https://github.com/macro-inc/macro/pull/6376): Added agent session search indexing.
