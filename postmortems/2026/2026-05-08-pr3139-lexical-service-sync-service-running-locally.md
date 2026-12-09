---
pr: 3139
title: "fix(local): lexical-service & sync-service running locally"
date: 2026-05-08
area: "local"
crates: []
paths:
  - "docker-compose.yml"
  - "js/.dockerignore"
  - "js/bun.lock"
  - "js/lexical-service/Dockerfile"
  - "js/lexical-service/bun.lock"
  - "js/lexical-service/package.json"
severity: user-facing
source: enriched
---

# fix(local): lexical-service & sync-service running locally

[#3139](https://github.com/macro-inc/macro/pull/3139), merged 2026-05-08.

## Symptom

The local Compose stack did not correctly run the lexical and sync services.

## Root cause

`docker-compose.yml` lacked the updated service wiring and built the lexical image from a context that excluded sibling packages.

## Fix

Compose includes both services in the local wiring and supplies the document permissions setting. The lexical Dockerfile uses the broader JavaScript build context to copy the lexical core and collaboration packages it needs.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
