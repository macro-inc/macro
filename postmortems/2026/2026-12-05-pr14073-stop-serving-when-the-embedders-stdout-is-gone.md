---
pr: 14073
title: "fix(macrod): stop serving when the embedder's stdout is gone"
date: 2026-12-05
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/ai/teammates/macrod/src/main.rs"
  - "crates/ai/teammates/macrod/src/service.rs"
  - "crates/ai/teammates/macrod/src/service/test.rs"
  - "postmortems/2026/2026-12-05-pr14073-stop-serving-when-the-embedders-stdout-is-gone.md"
severity: user-facing
source: written
---

# fix(macrod): stop serving when the embedder's stdout is gone

[#14073](https://github.com/macro-inc/macro/pull/14073), merged 2026-12-05.

## Symptom

None reported. A `macrod service` whose embedder stopped reading stdout kept pairing and serving while its events went nowhere.

## Root cause

`service.rs` `emit` wrote each event with `let _ = writeln!` and `let _ = flush`, discarding the error.

## Fix

`emit` returns the I/O error and each caller stops serving on it; the fatal message comes from the report's outermost context.

## How it was found

Code reading during a cleanup audit of macrod.

## Prevention

None added; a broken stdout pipe is hard to provoke in a unit test, and the error now propagates through `?` like any other.

## Prior art

None found.
