---
pr: 6491
title: "fix(cursor): a resumed session must not be stranded by a gap in its history"
date: 2026-09-16
area: "cursor"
crates:
  - "agent_harness"
  - "cursor_cloud_agents"
paths:
  - "crates/agent_harness/src/outbound/cursor/manager.rs"
  - "crates/cursor_cloud_agents/src/api.rs"
  - "crates/cursor_cloud_agents/src/api/wire.rs"
  - "crates/cursor_cloud_agents/src/domain/journal.rs"
  - "crates/cursor_cloud_agents/src/domain/model.rs"
  - "crates/cursor_cloud_agents/src/domain/ports.rs"
  - "crates/cursor_cloud_agents/src/domain/service.rs"
  - "crates/cursor_cloud_agents/src/domain/service/test.rs"
  - "crates/cursor_cloud_agents/src/testing.rs"
severity: user-facing
source: enriched
---

# fix(cursor): a resumed session must not be stranded by a gap in its history

[#6491](https://github.com/macro-inc/macro/pull/6491), merged 2026-09-16.

## Symptom

An idle hosted agent session could become impossible to resume and return 409 when a user sent a new message.

## Root cause

Session replay rejected a journaled run with frames but no recoverable opening prompt. After stream expiry, a mirrored run could retain its result without the original prompt.

## Fix

Allow replay to preserve existing history across a missing prompt in `cursor_cloud_agents/src/domain/service.rs`. Where possible, recover the prompt from the provider conversation by matching an unambiguous answer, and expose conversation lookup through the harness manager.

## How it was found

The PR body records session replay warnings about missing original prompts and 409 responses on resume.

## Prevention

The PR body records coverage for recovering a lost prompt and preserving the requirements for restored sessions.

## Prior art

- [#6453](https://github.com/macro-inc/macro/pull/6453): repaired another replay rejection that prevented loading and prompting an existing session.
