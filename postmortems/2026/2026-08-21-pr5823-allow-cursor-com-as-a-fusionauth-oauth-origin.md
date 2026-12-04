---
pr: 5823
title: "fix(mcp): allow cursor.com as a FusionAuth OAuth origin"
date: 2026-08-21
area: "mcp"
crates: []
paths:
  - "infra/stacks/fusionauth-instance/origins.ts"
severity: internal
source: enriched
---

# fix(mcp): allow cursor.com as a FusionAuth OAuth origin

[#5823](https://github.com/macro-inc/macro/pull/5823), merged 2026-08-21.

## Symptom

Cursor web could not finish MCP OAuth and received an invalid-origin error.

## Root cause

FusionAuth's authorized origins came from `ALLOWED_ORIGINS`, which omitted the Cursor web origin.

## Fix

Add the Cursor web origin to the local, development, and production lists in `infra/stacks/fusionauth-instance/origins.ts`. Pulumi uses those lists for FusionAuth's OAuth origin checks.

## How it was found

An authorization request with the Cursor web referrer returned `invalid_origin`.

## Prevention

No new regression test added.

## Prior art

None found.
