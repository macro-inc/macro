---
pr: 3024
title: "fix(ai): automations config"
date: 2026-05-04
area: "ai"
crates: []
paths:
  - "rust/cloud-storage/ai_tools/src/build_context.rs"
severity: user-facing
source: enriched
---

# fix(ai): automations config

[#3024](https://github.com/macro-inc/macro/pull/3024), merged 2026-05-04.

## Symptom

_not recorded_

## Root cause

`rust/cloud-storage/ai_tools/src/build_context.rs` declared an unused `SearchServiceUrl` environment setting.

## Fix

The AI tool context drops `SearchServiceUrl` from the environment declarations. The remaining service variables stay in the context's required configuration.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
