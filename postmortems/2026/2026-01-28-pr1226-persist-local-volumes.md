---
pr: 1226
title: "fix persist local volumes"
date: 2026-01-28
area: "unknown"
crates: []
paths:
  - ".env-local.enc"
  - "docker-compose-databases.yml"
  - "docker-compose.yml"
  - "infra/stacks/fusionauth-instance/docker-compose.yml"
  - "infra/stacks/fusionauth-instance/justfile"
  - "infra/stacks/opensearch/docker-compose-opensearch.yml"
severity: user-facing
source: enriched
---

# fix persist local volumes

[#1226](https://github.com/macro-inc/macro/pull/1226), merged 2026-01-28.

## Symptom

Local setup jobs needed to reuse persisted data across Compose runs.

## Root cause

The Compose definitions did not give the relevant data volumes consistent names.

## Fix

The database and authentication Compose files now declare explicit volume names. `docker-compose-databases.yml` hosts the shared search service, replacing the separate search Compose include.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
