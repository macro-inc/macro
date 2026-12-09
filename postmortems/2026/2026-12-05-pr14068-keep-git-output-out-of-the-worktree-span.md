---
pr: 14068
title: "fix(macrod): keep git output out of the worktree span"
date: 2026-12-05
area: "macrod"
crates:
  - "coding_agent_worker"
paths:
  - "crates/ai/teammates/macrod/src/herdr/repositories.rs"
  - "postmortems/2026/2026-12-05-pr14068-keep-git-output-out-of-the-worktree-span.md"
severity: internal
source: written
---

# fix(macrod): keep git output out of the worktree span

[#14068](https://github.com/macro-inc/macro/pull/14068), merged 2026-12-05.

## Symptom

A failed session worktree preparation exported an error event on the `macrod.workspace.worktree` span quoting git's stderr and local paths.

## Root cause

`Workspaces::prepare` had `#[tracing::instrument(..., err)]`, which records the returned error; the git wrapper embeds raw stderr in that error. The function's own doc said the span never carries the error text.

## Fix

Dropped `err`; `record_outcome` already records the outcome and an error status.

## How it was found

Code reading during a cleanup audit of macrod.

## Prevention

None added; CS-22 already says not to use `err` when the error can quote content.

## Prior art

- #5425 redacted payloads from error logs: redact where the error is emitted, not in a doc comment.
- #8724 traced a bridge without leaking identifiers: record only chosen span fields.
