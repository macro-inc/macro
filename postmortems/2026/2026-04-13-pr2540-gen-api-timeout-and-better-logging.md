---
pr: 2540
title: "fix(ci): gen-api timeout and better logging"
date: 2026-04-13
area: "ci"
crates: []
paths:
  - "js/app/scripts/generate-api-schema.ts"
severity: ci
source: enriched
---

# fix(ci): gen-api timeout and better logging

[#2540](https://github.com/macro-inc/macro/pull/2540), merged 2026-04-13.

## Symptom

The API generation step could hang during type checking, with little indication of which binary failed.

## Root cause

`generate-api-schema.ts` ran built binaries without an execution timeout or stderr reporting.

## Fix

The shared `runBinary` helper caps a binary run at 120 seconds. It captures stderr and includes it in failure reporting.

## How it was found

The PR body records hangs and failures during type checking.

## Prevention

No new regression test added.

## Prior art

None found.
