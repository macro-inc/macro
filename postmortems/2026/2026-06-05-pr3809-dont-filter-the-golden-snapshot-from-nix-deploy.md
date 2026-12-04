---
pr: 3809
title: "fix: dont filter the golden snapshot from nix deploy builds"
date: 2026-06-05
area: "repo"
crates: []
paths:
  - "flake.nix"
severity: user-facing
source: enriched
---

# fix: dont filter the golden snapshot from nix deploy builds

[#3809](https://github.com/macro-inc/macro/pull/3809), merged 2026-06-05.

## Symptom

Nix deployment sources omitted the golden snapshot binary.

## Root cause

The source filter in `flake.nix` had no branch for `.bin` paths.

## Fix

`flake.nix` adds `binFilter` to the source selection. Binary fixtures now survive
filtering for the deployment build.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
