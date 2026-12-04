---
pr: 5353
title: "fix(ci): cachix fallback"
date: 2026-07-31
area: "ci"
crates: []
paths:
  - ".github/actions/setup-cachix/action.yml"
severity: ci
source: enriched
---

# fix(ci): cachix fallback

[#5353](https://github.com/macro-inc/macro/pull/5353), merged 2026-07-31.

## Symptom

Nix CI could fail when the binary cache returned metadata for an artifact whose download was unavailable.

## Root cause

The setup action did not enable a local build fallback after failed cache download retries.

## Fix

In `.github/actions/setup-cachix/action.yml`, append `fallback = true` to the configuration exported in `GITHUB_ENV`. Preserve any existing runner configuration.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
