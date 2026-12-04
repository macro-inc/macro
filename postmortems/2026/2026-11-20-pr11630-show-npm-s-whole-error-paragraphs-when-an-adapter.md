---
pr: 11630
title: "fix(macrod): show npm's whole error paragraphs when an adapter install fails"
date: 2026-11-20
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/coding_agent_worker/src/tui/agent_catalog/npm_adapter.rs"
  - "crates/coding_agent_worker/src/tui/agent_catalog/test.rs"
severity: user-facing
source: enriched
---

# fix(macrod): show npm's whole error paragraphs when an adapter install fails

[#11630](https://github.com/macro-inc/macro/pull/11630), merged 2026-11-20.

## Symptom

A macrod adapter install error could show part of an npm explanation and omit its
remedy. Unrelated npm update notices could enter the summary.

## Root cause

 `failure_summary` capped raw error lines at three, even when npm wrapped one paragraph
across several lines.

## Fix

`crates/coding_agent_worker/src/tui/agent_catalog/npm_adapter.rs` groups wrapped errors
into bounded paragraphs, skips notice and warning lines, and places metadata last. Full
output remains in the warning log.

## How it was found

_not recorded_

## Prevention

`crates/coding_agent_worker/src/tui/agent_catalog/test.rs` covers real macOS permission
output, missing package and DNS failures, metadata handling, and output clipping.

## Prior art

- [#10315](https://github.com/macro-inc/macro/pull/10315): Introduces npm error summaries in Quickstart.
