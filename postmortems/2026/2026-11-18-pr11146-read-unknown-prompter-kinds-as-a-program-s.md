---
pr: 11146
title: "fix(agents): read unknown prompter kinds as a program's"
date: 2026-11-18
area: "agents"
crates:
  - "agent_harness"
  - "agent_session"
paths:
  - "crates/agent_harness/src/domain/model/test.rs"
  - "crates/agent_harness/src/domain/queue/test.rs"
  - "crates/agent_session/AGENTS.md"
  - "crates/agent_session/src/domain/model.rs"
  - "crates/agent_session/src/domain/model/test.rs"
  - "crates/agent_session/src/outbound/postgres.rs"
severity: user-facing
source: enriched
---

# fix(agents): read unknown prompter kinds as a program's

[#11146](https://github.com/macro-inc/macro/pull/11146), merged 2026-11-18.

## Symptom

A queued or stored turn with an unrecognized prompter kind could inherit user authority or fail to decode.

## Root cause

The database decoder defaulted unknown strings to `User`, while serde used a different decoder that rejected them.

## Fix

Use `PrompterKind::from_stored` for database, queue, and harness decoding. Treat unknown values as `System` with no acting user and preserve the less trusted kind when editing queued work.

## How it was found

_not recorded_

## Prevention

Add decoder and edit regressions in `agent_session/src/domain/model/test.rs` and `agent_harness/src/domain/model/test.rs` and `queue/test.rs`.

## Prior art

- [#10982](https://github.com/macro-inc/macro/pull/10982): Introduced the program-prompted turn restrictions extended by this change.
