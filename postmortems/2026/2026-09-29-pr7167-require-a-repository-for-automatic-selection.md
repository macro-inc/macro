---
pr: 7167
title: "fix(agents): require a repository for automatic selection"
date: 2026-09-29
area: "agents"
crates:
  - "agent_harness"
paths:
  - "crates/agent_harness/src/domain/mod.rs"
  - "crates/agent_harness/src/domain/repository_selection.rs"
  - "crates/agent_harness/src/domain/repository_selection/test.rs"
  - "crates/agent_harness/src/outbound/cursor/manager/test.rs"
  - "crates/agent_harness/src/outbound/cursor/repository_chooser.rs"
  - "crates/agent_harness/src/outbound/cursor/repository_chooser/system_prompt.md"
  - "crates/agent_harness/src/outbound/cursor/repository_chooser/test.rs"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): require a repository for automatic selection

[#7167](https://github.com/macro-inc/macro/pull/7167), merged 2026-09-29.

## Symptom

A hosted coding session could enter automatic setup without an accessible repository.

## Root cause

Repository selection did not uniformly require an accessible candidate or validate the final choice against the owner's listing.

## Fix

`repository_selection.rs` validates model choices, prefers the newest reachable repository already used, and falls back to the first reachable candidate. It returns a connect-repository error when there are no candidates.

## How it was found

_not recorded_

## Prevention

`crates/agent_harness/src/domain/repository_selection/test.rs` covers fallback and validation. The Cursor manager and repository chooser tests update selection coverage.

## Prior art

None found.
