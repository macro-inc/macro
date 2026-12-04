---
pr: 8638
title: "fix(local): put the harness on the auth network"
date: 2026-10-23
area: "local"
crates: []
paths:
  - "docker/docker-compose.yml"
severity: user-facing
source: enriched
---

# fix(local): put the harness on the auth network

[#8638](https://github.com/macro-inc/macro/pull/8638), merged 2026-10-23.

## Symptom

The local agent harness could crash-loop at startup while resolving the Gmail identity provider from FusionAuth.

## Root cause

Moving public MCP into the harness removed the previous service's attachment to the `auth` Compose network.

## Fix

`docker/docker-compose.yml` attaches the harness to `auth`. Public MCP can reach the identity provider during boot.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8469](https://github.com/macro-inc/macro/pull/8469): Moved public MCP into the harness.
