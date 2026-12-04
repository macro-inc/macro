---
pr: 12044
title: "fix(agent): drop a trailing <noop/> after prose in notification-only turns"
date: 2026-11-24
area: "agent"
crates:
  - "agent_fold"
  - "agent_inmem"
  - "agent_runtime_protocol"
  - "folds"
  - "prompt"
paths:
  - "crates/agent_inmem/src/outbound/rig_engine/unseen.md"
  - "crates/agent_runtime_protocol/AGENTS.md"
  - "crates/agent_runtime_protocol/src/domain/notification.rs"
  - "crates/folds/agent_fold/AGENTS.md"
  - "crates/folds/agent_fold/src/domain/fold/content.rs"
  - "crates/folds/agent_fold/src/domain/fold/replay.rs"
  - "crates/folds/agent_fold/src/domain/fold/state.rs"
  - "crates/folds/agent_fold/src/domain/fold/turn.rs"
  - "crates/folds/agent_fold/src/domain/test/notifications.rs"
  - "crates/folds/agent_fold/src/domain/test/replay.rs"
  - "crates/prompt/src/agent_session.rs"
  - "docs/design/agent-session-notifications.md"
severity: user-facing
source: backfilled
---

# fix(agent): drop a trailing <noop/> after prose in notification-only turns

[#12044](https://github.com/macro-inc/macro/pull/12044), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

A notification-only turn (a background wake from a system event, no user
message, no tool call) can be answered with prose followed by the noop
signal, e.g. `"Let me prepare the full import."` then a chunk
`"\n\n<noop/>"`. The fold only suppressed a reply that was exactly
`<noop/>` and stopped watching at the first chunk that could not start the
tag, so the tag streamed into the transcript, was persisted, and came back
on every reload. Tracked in bead mac-stor.

## Fix

```
notification turn, no tool activity (can_noop)
  chunk "Let me ... import."  -> shown
  chunk "\n\n<no"             -> held (could still be a trailing tag)
  chunk "op/>"                -> held
  end of turn (close_turn)    -> held == <noop/> after prose: dropped
                                 whole reply == <noop/>: silent turn (noop_turn)
                                 anything else held: shown
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
