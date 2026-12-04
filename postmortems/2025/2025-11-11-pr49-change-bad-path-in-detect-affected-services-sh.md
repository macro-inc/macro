---
pr: 49
title: "fix(ci): change bad path in detect-affected-services.sh"
date: 2025-11-11
area: "ci"
crates: []
paths:
  - ".github/scripts/detect-affected-services.sh"
severity: ci
source: enriched
---

# fix(ci): change bad path in detect-affected-services.sh

[#49](https://github.com/macro-inc/macro/pull/49), merged 2025-11-11.

## Symptom

The affected-service detector looked for its configuration at the wrong path when run in CI.

## Root cause

All three `jq` calls in `.github/scripts/detect-affected-services.sh` resolved `.github/services-config.json` one directory too shallow.

## Fix

Use `../../.github/services-config.json` to enumerate services and to read each service's source and stack paths. All three lookups now resolve the same configuration file.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
