---
pr: 11016
title: "fix(code-execution): mark requests to a trailing-dot SDK host"
date: 2026-11-17
area: "code-execution"
crates:
  - "code_execution"
paths:
  - "crates/code_execution/src/outbound/deno/bootstrap.mjs"
  - "crates/code_execution/src/outbound/deno/test.rs"
severity: user-facing
source: enriched
---

# fix(code-execution): mark requests to a trailing-dot SDK host

[#11016](https://github.com/macro-inc/macro/pull/11016), merged 2026-11-17.

## Symptom

A request to a configured SDK host could miss the execution marker used to enforce dry-run behavior.

## Root cause

The network permission check and the bootstrap wrapper used different hostname normalization rules.

## Fix

`bootstrap.mjs` canonicalizes both configured origins and request origins before comparing them. Equivalent SDK hosts receive the execution marker.

## How it was found

_not recorded_

## Prevention

`a_trailing_dot_host_is_still_marked` in `crates/code_execution/src/outbound/deno/test.rs` covers the normalization.

## Prior art

None found.
