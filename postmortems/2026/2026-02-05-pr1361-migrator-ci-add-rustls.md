---
pr: 1361
title: "fix: migrator ci add rustls"
date: 2026-02-05
area: "repo"
crates: []
paths:
  - ".github/actions/migrate-cloud-storage-db/action.yml"
severity: ci
source: enriched
---

# fix: migrator ci add rustls

[#1361](https://github.com/macro-inc/macro/pull/1361), merged 2026-02-05.

## Symptom

_not recorded_

## Root cause

The SQLx CLI install in `.github/actions/migrate-cloud-storage-db/action.yml` disabled default features and enabled only `postgres`.

## Fix

The action adds `rustls` to the SQLx CLI feature list. The PostgreSQL migrator build therefore includes TLS support.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
