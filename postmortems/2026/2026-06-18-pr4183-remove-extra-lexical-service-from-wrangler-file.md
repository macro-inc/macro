---
pr: 4183
title: "fix(lexical): remove extra lexical service from wrangler file"
date: 2026-06-18
area: "lexical"
crates: []
paths:
  - "js/lexical-service/wrangler.jsonc"
severity: user-facing
source: enriched
---

# fix(lexical): remove extra lexical service from wrangler file

[#4183](https://github.com/macro-inc/macro/pull/4183), merged 2026-06-18.

## Symptom

_not recorded_

## Root cause

`js/lexical-service/wrangler.jsonc` had a top-level worker name and production sync binding alongside environment-specific entries.

## Fix

Remove the top-level worker name, binding, and sync URL. Name the dev and production workers under their environments and explicitly bind the local environment to the dev sync service.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
