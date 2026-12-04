---
pr: 10962
title: "fix(code_execution): number OCaml SDK call events and span their outcome"
date: 2026-11-16
area: "code_execution"
crates:
  - "code_execution"
paths:
  - "crates/code_execution/src/outbound/deno.rs"
  - "crates/code_execution/src/outbound/deno/bootstrap.mjs"
  - "crates/code_execution/src/outbound/deno/test/ocaml.rs"
  - "crates/code_execution/src/outbound/ocaml.rs"
severity: user-facing
source: backfilled
---

# fix(code_execution): number OCaml SDK call events and span their outcome

[#10962](https://github.com/macro-inc/macro/pull/10962), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

OCaml code-mode runs showed none of their SDK calls in the session, because session activity only reads numeric request ids.

## Fix

The bootstrap numbers OCaml request events like the TypeScript SDK does, and the compile and Deno spans now record the bundle fingerprint and the run's outcome.

## How it was found

_not recorded_

## Prevention

`cargo test -p code_execution --lib -- --include-ignored` (55 passed, with the OCaml bundle); the OCaml SDK-call test now asserts numeric ids. The next PR's real-Deno test and the local-stack run show both calls as session rows.

## Prior art

_not recorded_
