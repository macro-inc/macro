---
pr: 1223
title: "fix bun gen-api on nixos"
date: 2026-01-28
area: "unknown"
crates: []
paths:
  - "js/app/scripts/generate-api-schema.ts"
  - "js/app/scripts/generate-dcs-tools.ts"
severity: user-facing
source: enriched
---

# fix bun gen-api on nixos

[#1223](https://github.com/macro-inc/macro/pull/1223), merged 2026-01-28.

## Symptom

API generation scripts failed to run their Biome step on NixOS.

## Root cause

Both `generate-api-schema.ts` and `generate-dcs-tools.ts` launched Biome through `bunx`.

## Fix

Detect NixOS and resolve Biome using a PATH with node_modules entries excluded. Use that executable for API schema checks and tool formatting, and use the normal `biome` command on other systems.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
