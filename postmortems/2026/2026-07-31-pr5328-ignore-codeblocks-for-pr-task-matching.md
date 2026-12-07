---
pr: 5328
title: "fix(github): ignore codeblocks for pr task matching"
date: 2026-07-31
area: "github"
crates:
  - "github"
paths:
  - "crates/github/src/domain/models/mod.rs"
  - "crates/github/src/domain/models/sync.rs"
  - "crates/github/src/domain/models/test.rs"
  - "crates/github/src/domain/service/sync/test.rs"
severity: user-facing
source: enriched
---

# fix(github): ignore codeblocks for pr task matching

[#5328](https://github.com/macro-inc/macro/pull/5328), merged 2026-07-31.

## Symptom

Code snippets in pull request text could create unrelated task links.

## Root cause

`ValidatedGithubWebhookEvent` exposed Markdown prose fields to task matching without removing inline code or fenced blocks.

## Fix

`sync.rs` strips Markdown code before returning prose fields and retains the branch as a separate matching source. `strip_markdown_code` handles fences and inline spans.

## How it was found

_not recorded_

## Prevention

`github/src/domain/models/test.rs` covers stripping and retained prose, and `github/src/domain/service/sync/test.rs` adds `team_task_reference_inside_markdown_code_links_nothing`.

## Prior art

- [#5326](https://github.com/macro-inc/macro/pull/5326): Corrected team task association in the same matching flow.
