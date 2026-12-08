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
source: enriched
---

# fix(code_execution): number OCaml SDK call events and span their outcome

[#10962](https://github.com/macro-inc/macro/pull/10962), merged 2026-11-16.

## Symptom

OCaml SDK calls did not appear as activity in the agent session.

## Root cause

The OCaml bootstrap emitted string request IDs while the activity decoder expected `u64`.

## Fix

Emit numeric request IDs in the OCaml bootstrap. Include the bundle fingerprint and run outcome on the compile and Deno spans.

## How it was found

An end-to-end OCaml `ExecuteCode` run emitted progress frames but left the activity record empty.

## Prevention

The PR body records updating the OCaml SDK call test in `code_execution` to assert numeric IDs.

## Prior art

None found.
