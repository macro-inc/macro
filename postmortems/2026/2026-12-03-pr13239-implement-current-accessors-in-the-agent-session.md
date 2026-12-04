---
pr: 13239
title: "fix(soup-realtime): implement current_accessors in the agent session event test"
date: 2026-12-03
area: "soup-realtime"
crates:
  - "soup_realtime"
paths:
  - "crates/soup_realtime/src/inbound/kafka_consumer/test/agent_session_events.rs"
severity: user-facing
source: backfilled
---

# fix(soup-realtime): implement current_accessors in the agent session event test

[#13239](https://github.com/macro-inc/macro/pull/13239), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

The soup_realtime test suite no longer compiles on main, which fails the Rust test job on every pull request.

## Fix

The agent session event test's access expander now implements `current_accessors`, the method the `UserAccessExpander` trait was renamed to while that test was in review.

## How it was found

_not recorded_

## Prevention

`cargo test -p soup_realtime` passes locally (94 tests).

## Prior art

_not recorded_
