---
pr: 11099
title: "fix(web): open PR mentions and agent PR links on GitHub"
date: 2026-11-17
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentSessionCodeDetails.tsx"
  - "apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx"
  - "apps/web/src/features/agents-view/views/AgentSessionListItem.tsx"
  - "apps/web/src/features/block-agent/component/AgentPullRequestChip.test.tsx"
  - "apps/web/src/features/block-agent/component/AgentPullRequestChip.tsx"
  - "apps/web/src/features/block-pr/util/pr-github-url.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.tsx"
  - "docs/agent-guide/ai-chat.md"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/pull-requests.md"
severity: user-facing
source: enriched
---

# fix(web): open PR mentions and agent PR links on GitHub

[#11099](https://github.com/macro-inc/macro/pull/11099), merged 2026-11-17.

## Symptom

Clicking a pull request mention or agent session PR button opened the in-app split instead of the GitHub pull request.

## Root cause

The synced pull request actions used the app's entity navigation path.

## Fix

The mention, header chip, and session row now use the resolved GitHub URL through external navigation. `pr-github-url.ts` supplies the URL for synced PRs, and a mention can still open its split while the external URL is unknown.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#6641](https://github.com/macro-inc/macro/pull/6641): Changed the same sidebar PR link to open the synced entity.
