---
pr: 13326
title: "fix(macro-box): give the browser network awk for its usage reports"
date: 2026-12-03
area: "macro-box"
crates: []
paths:
  - "nix/macro-box/_agent.nix"
severity: user-facing
source: backfilled
---

# fix(macro-box): give the browser network awk for its usage reports

[#13326](https://github.com/macro-inc/macro/pull/13326), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The browser network's usage report sums gost's transfer counters with `awk`, but `agent-browser-net` does not have `awk` on its path. The report fails quietly, so no proxy usage reaches Macro. The browser network keeps working.

## Fix

Adds `pkgs.gawk` to `agent-browser-net`'s `runtimeInputs`. With it, the macro-box VM test receives the usage reports.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
