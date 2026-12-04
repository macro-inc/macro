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
source: backfilled
---

# fix(agents): read unknown prompter kinds as a program's

[#11146](https://github.com/macro-inc/macro/pull/11146), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

`PrompterKind::from_stored` read any unknown `turn_prompter_kind` as `User`, and the kind's serde form rejected unknown strings outright. `User` is the trusted kind: it may decide reviews and address an app tab. A decode that cannot tell what wrote a turn should grant nothing, not the most.

## Fix

- One decoder, `PrompterKind::from_stored`, reads all three paths: the `turn_prompter_kind` column, `StoredQueuedAction.prompter`, and the harness command's `prompter` (`DeliverAction`, `EditQueued`). The serde form decodes through it (`#[serde(from = "String")]`).
- An unknown kind reads as `System`, which has no acting user (`TurnPrompter::acting_user` is `None`), so it spends none of the owner's access and never counts as their word. Each one logs the same structured warning with the raw value.
- A missing kind still reads as `User`, as legacy rows and entries do (the column default and `#[serde(default)]`); `program` stays `Program`.
- An edit keeps the less trusted of the prompt's and the editor's kinds, so an unknown-kind edit can't leave a person's prompt as theirs.
- `agent_session/AGENTS.md` states the rule.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
