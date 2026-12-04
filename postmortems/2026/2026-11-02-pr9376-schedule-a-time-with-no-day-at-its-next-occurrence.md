---
pr: 9376
title: "fix(universal-input): schedule a time with no day at its next occurrence"
date: 2026-11-02
area: "universal-input"
crates:
  - "universal_input"
paths:
  - "crates/universal_input/src/domain/temporal/resolve.rs"
  - "crates/universal_input/src/domain/temporal/resolve/test.rs"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(universal-input): schedule a time with no day at its next occurrence

[#9376](https://github.com/macro-inc/macro/pull/9376), merged 2026-11-02.

## Symptom

Universal input could omit the time from a calendar draft that named a clock without a day. The same input could cause task extraction to fail entirely.

## Root cause

The temporal resolver in `universal_input/src/domain/temporal/resolve.rs` required a date to accompany a clock.

## Fix

Resolve a clock-only value to its next occurrence relative to the reference time. Use today if it has yet to pass and tomorrow otherwise, for both event starts and task deadlines.

## How it was found

_not recorded_

## Prevention

`temporal/resolve/test.rs` covers clock-only starts and preservation of a task deadline.

## Prior art

None found.
