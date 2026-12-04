---
pr: 12751
title: "fix(code-execution): say when a program runs out of memory"
date: 2026-12-02
area: "code-execution"
crates:
  - "code_execution"
paths:
  - "crates/code_execution/README.md"
  - "crates/code_execution/src/domain/models.rs"
  - "crates/code_execution/src/outbound/deno.rs"
  - "crates/code_execution/src/outbound/deno/test.rs"
severity: user-facing
source: enriched
---

# fix(code-execution): say when a program runs out of memory

[#12751](https://github.com/macro-inc/macro/pull/12751), merged 2026-12-02.

## Symptom

A program that exhausted the Deno heap could report only that it exited without a result.

## Root cause

The child could terminate before writing its final frame, and the parent did not classify that exit as a capacity failure.

## Fix

Classify the unanswered heap-limit termination in `code_execution/src/outbound/deno.rs` as a `Limit` failure. Return a message that says the program ran out of memory.

## How it was found

Production logs showed repeated signal-5 child exits without a terminal answer.

## Prevention

Added child termination coverage in `code_execution/src/outbound/deno/test.rs`.

## Prior art

None found.
