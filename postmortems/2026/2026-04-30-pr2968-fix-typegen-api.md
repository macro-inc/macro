---
pr: 2968
title: "fix: fix typegen api"
date: 2026-04-30
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/ai_tools/src/lib.rs"
  - "rust/cloud-storage/ai_toolset/src/schema/generate.rs"
severity: user-facing
source: enriched
---

# fix: fix typegen api

[#2968](https://github.com/macro-inc/macro/pull/2968), merged 2026-04-30.

## Symptom

_not recorded_

## Root cause

`ai_tools/src/lib.rs` assembled tool schema definitions, registration, and collision handling inline in the API helper.

## Fix

Add `CombinedToolSchemasBuilder` in `ai_toolset/src/schema/generate.rs` to share one configured schema generator across merged tool sets. Build and normalize the combined schemas through that helper from `ai_tools/src/lib.rs`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2931](https://github.com/macro-inc/macro/pull/2931): Previously changed tool type generation in the same files.
