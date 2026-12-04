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
source: enriched
---

# fix(soup-realtime): implement current_accessors in the agent session event test

[#13239](https://github.com/macro-inc/macro/pull/13239), merged 2026-12-03.

## Symptom

The `soup_realtime` test suite did not compile, failing the Rust test job.

## Root cause

The agent session test double in `agent_session_events.rs` still implemented `current_channel_members` after the `UserAccessExpander` method was renamed.

## Fix

The test double implements `current_accessors` to match the current trait. This restores compilation of the agent session event tests.

## How it was found

`cargo test -p soup_realtime` failed with E0407 and E0046 at the test implementation.

## Prevention

No new regression test added.

## Prior art

None found.
