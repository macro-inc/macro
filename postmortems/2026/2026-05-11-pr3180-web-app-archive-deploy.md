---
pr: 3180
title: "fix web app archive deploy"
date: 2026-05-11
area: "unknown"
crates: []
paths:
  - "infra/stacks/web-app/index.ts"
severity: internal
source: enriched
---

# fix web app archive deploy

[#3180](https://github.com/macro-inc/macro/pull/3180), merged 2026-05-11.

## Symptom

The production web deploy deleted the app archive used by automatic updates.

## Root cause

The asset sync in `infra/stacks/web-app/index.ts` used S3 `--delete` without excluding
the separately uploaded archive.

## Fix

`syncAssetsCommand` excludes `app/app-archive.zip` from its sync. Deployments can still
remove obsolete web assets while preserving the update archive.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2940](https://github.com/macro-inc/macro/pull/2940): Also fixes handling of the same archive's S3 path.
