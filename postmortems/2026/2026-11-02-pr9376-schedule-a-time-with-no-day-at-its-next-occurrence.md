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
source: backfilled
---

# fix(universal-input): schedule a time with no day at its next occurrence

[#9376](https://github.com/macro-inc/macro/pull/9376), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

A draft such as "Team sync at 3pm" names a time but no day. The temporal
model reports the clock, but the resolver only built a start when it had
both a date and a clock, so the event draft came back with no start or end
and the composer asked for a time the text already gave. A task deadline
such as "by 3pm" was worse: the task path rejected a clock without a date,
which failed the whole extraction and dropped every other suggested field.

## Fix

- `crates/universal_input/src/domain/temporal/resolve.rs`: a clock with no
  date resolves to today, or to tomorrow once that clock has passed the
  reference time. This matches how an upcoming weekday already rolls
  forward when its clock is behind the reference time.
- The resolver's date-only flag had no remaining effect, so it is removed
  from `start` and its two call sites.
- `resolve/test.rs`: covers an event clock still ahead today, one that has
  passed (rolls to tomorrow), and a task deadline with only a clock.
- `docs/agent-guide/navigation.md`: describes how a time with no day
  resolves in the Command K draft.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
