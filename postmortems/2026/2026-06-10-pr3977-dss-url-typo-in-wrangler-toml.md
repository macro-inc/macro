---
pr: 3977
title: "fix: dss url typo in wrangler.toml"
date: 2026-06-10
area: "repo"
crates: []
paths:
  - "rust/sync-service/wrangler.toml"
severity: user-facing
source: enriched
---

# fix: dss url typo in wrangler.toml

[#3977](https://github.com/macro-inc/macro/pull/3977), merged 2026-06-10.

## Symptom

The sync worker was configured to call an incorrect document storage hostname.

## Root cause

The `DSS_URL` values in `rust/sync-service/wrangler.toml` used the old hostname prefix.

## Fix

Use the cloud storage hostname for the development and production values. Apply the same correction to the local worker configuration that points at development storage.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
