---
pr: 2916
title: "fix(local): make urls dns valid, add notification ingress env var"
date: 2026-04-28
area: "local"
crates: []
paths:
  - ".env-local.enc"
  - ".env-localdev.enc"
  - "docker-compose-databases.yml"
  - "docker-compose.yml"
  - "local_stack.just"
severity: user-facing
source: enriched
---

# fix(local): make urls dns valid, add notification ingress env var

[#2916](https://github.com/macro-inc/macro/pull/2916), merged 2026-04-28.

## Symptom

_not recorded_

## Root cause

Several local service endpoints needed DNS-compatible names, and the database readiness check used the wrong username.

## Fix

`docker-compose.yml` assigns DNS aliases to the local services and the encrypted local environment files update service URL configuration. `docker-compose-databases.yml` changes `pg_isready` to use the configured database user.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
