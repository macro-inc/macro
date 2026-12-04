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
source: backfilled
---

# fix(agents): open mentioned agents with their configured instructions

[#6998](https://github.com/macro-inc/macro/pull/6998), merged 2026-09-26.

## Symptom

Agents `@`-mentioned in a channel behaved differently from the same agent opened as a dedicated session: they never received their system prompt.

The mention path (`AgentHarnessInner::open`) created the session row with `instructions: None` ("a mention carries no instructions"), a leftover from before user/team agents carried configured instructions on `AgentRuntimeConfig`. The create-menu path (`open_managed_session`) snapshots the persona's `instructions` onto the row, and the runtimes that build a system prompt (`InMemory` via `SessionFacts`, `ClaudeCloud` at create) read them from that row. So a mentioned agent ran with no instructions at all.

## Root cause

_not recorded_

## Fix

- `open()` now snapshots the resolved runtime's `instructions` onto the session row, blank normalised to `None`, exactly as the create-menu path does.
- Doc comments on `AgentRuntimeConfig.instructions` and `AgentKind` updated to match what actually reads them.

## How it was found

_not recorded_

## Prevention

- Extended `open_sends_context_but_not_agent_instructions_to_the_agent_prompt` to assert the row carries the instructions (still asserting they are not folded into the prompt body). Fails on `main` with `left: None, right: Some("Diagnose first.")`.
- Added `open_stores_no_instructions_when_the_agent_has_only_blank_ones`.
- `cargo test -p agent_harness --lib`: 307 passed.
- `just check`: OK. `cargo clippy -p agent_harness --tests`: only a pre-existing warning.



<div><a href="https://cursor.com/agents/bc-dce7b536-445b-4026-98ff-06745b89a345?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-dce7b536-445b-4026-98ff-06745b89a345&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
