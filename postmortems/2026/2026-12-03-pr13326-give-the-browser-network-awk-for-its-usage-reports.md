---
pr: 13326
title: "fix(macro-box): give the browser network awk for its usage reports"
date: 2026-12-03
area: "macro-box"
crates: []
paths:
  - "nix/macro-box/_agent.nix"
severity: user-facing
source: enriched
---

# fix(macro-box): give the browser network awk for its usage reports

[#13326](https://github.com/macro-inc/macro/pull/13326), merged 2026-12-03.

## Symptom

Browser proxy usage reports were missing even though the browser network worked.

## Root cause

The `agent-browser-net` report used `awk` to sum transfer counters, but its runtime path did not include it.

## Fix

In `nix/macro-box/_agent.nix`, `agent-browser-net` adds `pkgs.gawk` to its runtime inputs. The usage report can now sum the counters.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
