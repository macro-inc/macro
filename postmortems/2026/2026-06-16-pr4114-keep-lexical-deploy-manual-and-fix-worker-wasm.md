---
pr: 4114
title: "fix(ci): keep lexical deploy manual and fix Worker wasm bundle"
date: 2026-06-16
area: "ci"
crates: []
paths:
  - ".github/workflows/deploy-lexical-service-dev-push.yml"
  - ".github/workflows/deploy-lexical-service.yml"
  - ".github/workflows/release-production.yml"
  - "js/lexical-service/wrangler.jsonc"
severity: ci
source: enriched
---

# fix(ci): keep lexical deploy manual and fix Worker wasm bundle

[#4114](https://github.com/macro-inc/macro/pull/4114), merged 2026-06-16.

## Symptom

_not recorded_

## Root cause

The Lexical worker used the default CRDT package entry during bundling.

## Fix

`js/lexical-service/wrangler.jsonc` aliases the CRDT package to its bundler entry for WASM.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4110](https://github.com/macro-inc/macro/pull/4110): moved the Lexical deployment to a manual trigger.
