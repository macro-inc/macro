---
pr: 12251
title: "fix(cache-diff-fuzz): ignore the lock timings queued writes report"
date: 2026-11-26
area: "cache-diff-fuzz"
crates:
  - "cache-diff-fuzz"
  - "client"
paths:
  - "crates/client/cache-diff-fuzz/AGENTS.md"
  - "crates/client/cache-diff-fuzz/src/exec.rs"
  - "crates/client/cache-diff-fuzz/src/normalize.rs"
  - "crates/client/cache-diff-fuzz/src/normalize/test.rs"
severity: user-facing
source: enriched
---

# fix(cache-diff-fuzz): ignore the lock timings queued writes report

[#12251](https://github.com/macro-inc/macro/pull/12251), merged 2026-11-26.

## Symptom

The cache differential fuzzer reported differences for 199 of 200 seeds comparing main with itself.

## Root cause

Answer hashes included queued write lock wait and hold times, which vary across runs.

## Fix

Normalize top-level `engine` timing-only metadata in `Normalizer::answer`. Keep other engine values and similarly shaped response data in the comparison.

## How it was found

A self-comparison on main exposed the timing-only differences.

## Prevention

`crates/client/cache-diff-fuzz/src/normalize/test.rs` checks differing timings, absent timings, and retention of real response data.

## Prior art

None found.
