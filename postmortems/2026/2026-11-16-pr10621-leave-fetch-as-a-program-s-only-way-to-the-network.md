---
pr: 10621
title: "fix(code-execution): leave fetch as a program's only way to the network"
date: 2026-11-16
area: "code-execution"
crates:
  - "code_execution"
paths:
  - "crates/code_execution/AGENTS.md"
  - "crates/code_execution/README.md"
  - "crates/code_execution/src/outbound/deno.rs"
  - "crates/code_execution/src/outbound/deno/bootstrap.mjs"
  - "crates/code_execution/src/outbound/deno/test.rs"
  - "crates/code_execution/src/outbound/deno/unavailable.mjs"
severity: user-facing
source: enriched
---

# fix(code-execution): leave fetch as a program's only way to the network

[#10621](https://github.com/macro-inc/macro/pull/10621), merged 2026-11-16.

## Symptom

Code execution did not consistently distinguish program requests from human requests.

## Root cause

The runtime exposed network-capable paths outside its controlled fetch wrapper.

## Fix

Restrict direct network capabilities in `crates/code_execution/src/outbound/deno/bootstrap.mjs` and use an allowlist of safe runtime modules in `deno.rs`. Keep SDK traffic on the instrumented fetch path.

## How it was found

_not recorded_

## Prevention

Add runtime isolation and module coverage in `crates/code_execution/src/outbound/deno/test.rs`.

## Prior art

None found.
