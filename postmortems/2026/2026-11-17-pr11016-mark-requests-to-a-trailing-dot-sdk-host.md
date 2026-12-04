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
source: backfilled
---

# fix(code-execution): mark requests to a trailing-dot SDK host

[#11016](https://github.com/macro-inc/macro/pull/11016), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Deno's `--allow-net=gateway.macro.com:443` also lets `https://gateway.macro.com./` through, but the sandbox fetch wrapper matched URL origins, which keep the trailing dot. Such a request reached the API without `x-macro-code-execution`, and a dry run would not hold back its writes.

## Fix

- The wrapper compares origins with the hostname's trailing dot stripped (a double dot is rejected by fetch itself).
- `a_trailing_dot_host_is_still_marked` covers it. Case variants and an explicit default port already normalise in `URL`, and IP forms of an allowed host are refused by `--allow-net`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
