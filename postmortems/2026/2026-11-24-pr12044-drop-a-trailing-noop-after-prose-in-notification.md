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
source: enriched
---

# fix(agent): drop a trailing <noop/> after prose in notification-only turns

[#12044](https://github.com/macro-inc/macro/pull/12044), merged 2026-11-24.

## Symptom

A notification-only agent turn could display a trailing noop tag after prose, including after reload.

## Root cause

In `agent_fold/src/domain/fold/content.rs`, the fold watched only for a whole-reply noop and stopped checking once normal prose appeared.

## Fix

Buffer a possible trailing noop while the turn still qualifies for suppression. Resolve held text in `close_turn` so live and replayed output agree, and preserve tags followed by more text.

## How it was found

_not recorded_

## Prevention

Add trailing-tag and stop-less response coverage in `crates/folds/agent_fold/src/domain/test/notifications.rs` and `replay.rs`.

## Prior art

None found.
