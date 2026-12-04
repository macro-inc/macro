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
source: backfilled
---

# fix(pr): hide merge on drafts and until CI is passing

[#7818](https://github.com/macro-inc/macro/pull/7818), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Coding agents were opening draft pull requests, so Merge could not succeed. Agents are now told to open pull requests ready for review and to get CI passing before handing off, and Merge stays hidden until that is true.

- The shared system prompt, the coding-agent dispatch handoff, the repository guide, and Macro Internal MCP instructions all require a pull request that is ready for review, with CI passing.
- The Merge button on the pull request page and on the channel magic chip renders only when the pull request is open, not a draft, and every check on the head commit has finished with a success, skipped, or neutral conclusion. Missing checks, a check still running, or a failing check hides it.

## How it was found

_not recorded_

## Prevention

- `cargo test -p prompt` (25 tests, including the new prompt assertions)
- `cargo clippy -p prompt --all-targets -- -D warnings`
- Vitest for the merge readiness helper, `MergePullRequestButton`, and the pull request magic chip (11 tests)
- Biome CI on the changed web files

`cargo test -p agent_harness_service` did not compile in this environment (`rdkafka-sys` needs curl headers). The internal MCP instruction string is covered by the prompt crate test; the harness service test that asserts the initialize payload still includes it will run in CI.



<div><a href="https://cursor.com/agents/bc-6bed365f-2f4d-4be9-a754-43914ef2875e?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-6bed365f-2f4d-4be9-a754-43914ef2875e&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
