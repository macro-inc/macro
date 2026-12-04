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
source: backfilled
---

# fix(search): prevent accidental agent index creation

[#6495](https://github.com/macro-inc/macro/pull/6495), merged 2026-09-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Agent-session parent writes could silently create a physical `agent_sessions` index when the alias was missing, inferring the relation as text and breaking subsequent child writes. Require an existing alias for normal parent and bulk writes so missing setup fails instead of creating the wrong index.

Index creation remains manual using the existing canonical declaration, which already defines the correct join mapping. Explicit backfill index overrides remain supported. Remove the dedicated one-off migration script and document its manual atomic repair instead, including deletion of the old search projection and no historical backfill. Deployment workflows and generic provisioning helpers are unchanged.

Validation: 138 OpenSearch-client Rust tests and one doctest; 35 existing helper tests; `just check`. The alias guard and explicit override behavior are covered by HTTP request tests. The unchanged guard was also previously exercised against local OpenSearch, where a missing alias was rejected without creating an index.

Production repair has not been executed by this PR.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
