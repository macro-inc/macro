---
pr: 3084
title: "fix(sps): use internal_auth_key when calling lexical-service"
date: 2026-05-06
area: "sps"
crates: []
paths:
  - "infra/stacks/search-processing-service/Pulumi.dev.yaml"
  - "infra/stacks/search-processing-service/Pulumi.prod.yaml"
  - "infra/stacks/search-processing-service/index.ts"
  - "rust/cloud-storage/search_processing_service/src/config.rs"
  - "rust/cloud-storage/search_processing_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(sps): use internal_auth_key when calling lexical-service

[#3084](https://github.com/macro-inc/macro/pull/3084), merged 2026-05-06.

## Symptom

_not recorded_

## Root cause

Search processing had a separate sync-service authentication key wired into its stack and runtime configuration.

## Fix

Search processing uses the internal authentication key for lexical service calls. Its `config.rs` and Pulumi stack remove the dedicated sync-service key wiring.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
