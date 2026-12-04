---
pr: 8638
title: "fix(local): put the harness on the auth network"
date: 2026-10-23
area: "local"
crates: []
paths:
  - "docker/docker-compose.yml"
severity: user-facing
source: backfilled
---

# fix(local): put the harness on the auth network

[#8638](https://github.com/macro-inc/macro/pull/8638), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

#8469 moved public MCP into the harness but dropped `mcp_service`'s `auth` network with it. Public MCP resolves the Google identity provider in FusionAuth at boot, so every local stack's harness crash-loops with `failed to look up Google Gmail identity provider in FusionAuth`.

## Fix

The harness joins `auth` in `docker/docker-compose.yml`, like the removed `mcp_service` did.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
