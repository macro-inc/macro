---
pr: 7818
title: "fix(pr): hide merge on drafts and until CI is passing"
date: 2026-10-09
area: "pr"
crates:
  - "agent_harness_service"
  - "prompt"
  - "web"
paths:
  - "CLAUDE.md"
  - "Cargo.lock"
  - "apps/web/src/features/block-pr/component/MergePullRequestButton.test.tsx"
  - "apps/web/src/features/block-pr/component/MergePullRequestButton.tsx"
  - "apps/web/src/features/block-pr/data/queries.ts"
  - "apps/web/src/features/block-pr/primitives/pull-request-ready-to-merge.test.ts"
  - "apps/web/src/features/block-pr/primitives/pull-request-ready-to-merge.ts"
  - "apps/web/src/features/block-pr/views/PrDetail.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/MagicChipPullRequest.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/MagicChip/MagicChipPullRequest.tsx"
  - "apps/web/src/lib/queries/storage/github-pull-requests.ts"
  - "crates/prompt/src/about_macro.rs"
  - "crates/prompt/src/coding_agents.rs"
  - "crates/prompt/src/coding_agents.txt"
  - "crates/prompt/src/lib.rs"
  - "crates/prompt/src/pull_requests.rs"
  - "docs/AGENT_GUIDE/channels.md"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "services/agent_harness_service/Cargo.toml"
  - "services/agent_harness_service/src/internal_mcp.rs"
  - "services/agent_harness_service/src/internal_mcp/test.rs"
severity: user-facing
source: enriched
---

# fix(pr): hide merge on drafts and until CI is passing

[#7818](https://github.com/macro-inc/macro/pull/7818), merged 2026-10-09.

## Symptom

The app offered Merge for draft pull requests or pull requests without passing CI, where the action could fail.

## Root cause

The merge controls did not require draft state and head check status. Coding-agent instructions also allowed draft handoff in practice.

## Fix

The detail page and Magic Chip show Merge only for an open, ready pull request with completed acceptable head checks. Prompt, dispatch, MCP, and repository guidance now require agents to hand off ready pull requests after CI passes.

## How it was found

_not recorded_

## Prevention

The merge-readiness helper tests, `MergePullRequestButton.test.tsx`, and the Magic Chip tests cover button gating. The prompt tests check the new instructions.

## Prior art

- [#6410](https://github.com/macro-inc/macro/pull/6410): Put pull-request instructions in the shared system prompt.
