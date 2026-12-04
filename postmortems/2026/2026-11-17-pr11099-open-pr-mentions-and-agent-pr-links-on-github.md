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
source: backfilled
---

# fix(web): open PR mentions and agent PR links on GitHub

[#11099](https://github.com/macro-inc/macro/pull/11099), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

Clicking a pull request mention, or the PR button in an agent session's header, opened Macro's own PR view in a split. For now these should take people straight to the pull request on GitHub.

## Fix

- `PullRequestMention.tsx`: an inline PR mention opens its GitHub URL through `openExternalUrl`. On the web that is a new tab; in the desktop app it is the system browser. This covers messages, documents and every other place the chip renders. The URL comes from the mention node, then from the synced PR: its recorded URL, or one built from its `owner/repo/pull/N` key. The PR link in an agent's Magic Chip (`PullRequestEntityLink`) opens the same way.
- `AgentPullRequestChip.tsx`: the session header's PR chip opens the synced PR's GitHub URL. Before the PR syncs, the chip was already a GitHub link. The hover preview and live status stay.
- `AgentSessionListItem.tsx`: a session row's `#N` in the Agents and Home sidebars opens GitHub too, and its label says so.
- `pr-github-url.ts`: `pullRequestGithubUrl` gives a synced PR's GitHub URL. A mention's own URL is used only when it is a GitHub pull request URL.
- The in-app PR view is unchanged, and Reviews still opens it. A mention opens the PR split only while its GitHub URL is still unknown.
- The documents, pull-requests and AI chat agent guides say where these clicks go.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agents-view/components/AgentsSidebar.test.tsx`
- `apps/web/src/features/block-agent/component/AgentPullRequestChip.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.test.tsx`

## Prior art

_not recorded_
