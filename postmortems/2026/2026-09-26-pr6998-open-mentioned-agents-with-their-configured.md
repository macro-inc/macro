---
pr: 6998
title: "fix(agents): open mentioned agents with their configured instructions"
date: 2026-09-26
area: "agents"
crates:
  - "agent_harness"
paths:
  - "crates/agent_harness/src/domain/model.rs"
  - "crates/agent_harness/src/domain/service/open.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
severity: user-facing
source: enriched
---

# fix(agents): open mentioned agents with their configured instructions

[#6998](https://github.com/macro-inc/macro/pull/6998), merged 2026-09-26.

## Symptom

An agent opened by a channel mention could run without the configured system instructions that a dedicated session received.

## Root cause

`AgentHarnessInner::open` wrote `instructions: None` to the session, while the runtime reads system instructions from that row.

## Fix

`crates/agent_harness/src/domain/service/open.rs` copies the resolved runtime instructions to the new session and normalizes blank text to absent. The instructions remain separate from the user's prompt.

## How it was found

_not recorded_

## Prevention

`crates/agent_harness/src/domain/service/test.rs` checks that mention-created sessions store configured instructions, keep them out of the user prompt, and normalize blanks.

## Prior art

None found.
