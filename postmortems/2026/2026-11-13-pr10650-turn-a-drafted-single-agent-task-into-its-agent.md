---
pr: 10650
title: "fix(routines): turn a drafted single agent task into its agent step"
date: 2026-11-13
area: "routines"
crates:
  - "scheduled_action"
  - "sdk"
paths:
  - "crates/scheduled_action/AGENTS.md"
  - "crates/scheduled_action/src/domain/drafts.rs"
  - "crates/scheduled_action/src/domain/drafts/test.rs"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/README.md"
  - "packages/sdk/src/entities/routines/namespace.ts"
  - "packages/sdk/src/entities/routines/routine.ts"
severity: user-facing
source: enriched
---

# fix(routines): turn a drafted single agent task into its agent step

[#10650](https://github.com/macro-inc/macro/pull/10650), merged 2026-11-13.

## Symptom

A routine draft could fail even after its drafting agent successfully checked a valid single-agent task.

## Root cause

`drafts.rs` extracted only the `steps` array, while the SDK also accepted a legacy single-agent task shape.

## Fix

`task_steps` converts a checked single-agent task to an agent step carrying its prompt and user prompt. It validates that the legacy task meets draft rules before accepting it.

## How it was found

The drafting evaluation found a one-time reminder that passed the check but produced no draft.

## Prevention

`crates/scheduled_action/src/domain/drafts/test.rs` adds coverage for a checked single-agent task.

## Prior art

- [#10041](https://github.com/macro-inc/macro/pull/10041): Introduced drafting in a hidden agent session that checks the proposed routine.
