---
pr: 13853
title: "fix(hosted_runtimes): keep a timer due when its computer can't be read"
date: 2026-12-04
area: "hosted_runtimes"
crates:
  - "hosted_runtimes"
paths:
  - "crates/ai/teammates/hosted_runtimes/core/src/operator.rs"
  - "crates/ai/teammates/hosted_runtimes/core/src/operator/test/redeploy.rs"
  - "postmortems/2026/2026-12-04-pr13853-keep-a-timer-due-when-its-computer-can-t-be-read.md"
severity: user-facing
source: written
---

# fix(hosted_runtimes): keep a timer due when its computer can't be read

[#13853](https://github.com/macro-inc/macro/pull/13853), merged 2026-12-04.

## Symptom

A database blip during the timer pass could crash a running computer.

## Root cause

`fire_timers` turned `repo.get` errors into `None` (`.ok().flatten()`), which reads as "no instance" for a `MacrodMissing` timer, so the computer was marked crashed.

## Fix

A timer whose computer can't be read is skipped with a warning and stays due for the next pass.

## How it was found

Code reading (an audit of the computers control plane).

## Prevention

`operator/test/redeploy.rs`: a failed read leaves the timer due, applies no `MacrodMissing`, and the next pass fires it with what the fleet says.

## Prior art

None found. #13844 fixed the sibling default-guess in move verification the same day.
