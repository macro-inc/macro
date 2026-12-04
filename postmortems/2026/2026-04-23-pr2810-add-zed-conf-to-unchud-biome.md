---
pr: 2810
title: "fix(zed/conf): add zed conf to unchud biome"
date: 2026-04-23
area: "zed/conf"
crates: []
paths:
  - "js/.zed/settings.json"
severity: user-facing
source: enriched
---

# fix(zed/conf): add zed conf to unchud biome

[#2810](https://github.com/macro-inc/macro/pull/2810), merged 2026-04-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`js/.zed/settings.json` tells Zed's Biome language server to use `app/biome.jsonc`. It requires that configuration file before starting Biome.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
