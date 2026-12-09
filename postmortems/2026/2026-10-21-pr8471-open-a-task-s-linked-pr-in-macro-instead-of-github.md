---
pr: 8471
title: "fix(tasks): open a task's linked PR in Macro instead of GitHub"
date: 2026-10-21
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/InlineTaskGithubPullRequests.test.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskGithubPullRequests.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(tasks): open a task's linked PR in Macro instead of GitHub

[#8471](https://github.com/macro-inc/macro/pull/8471), merged 2026-10-21.

## Symptom

Clicking the pull request pill beside a task's properties opened GitHub directly even
for a synced pull request.

## Root cause

 `InlineTaskGithubPullRequests` always rendered an external link and did not use the
synced foreign entity ID to open the in-app pull request.

## Fix

`apps/web/src/features/block-md/component/InlineTaskGithubPullRequests.tsx` opens a
synced pull request through the split layout when the summary block is enabled. Unsynced
pull requests retain the external link, and both render `PullRequestPillFace`.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-md/component/InlineTaskGithubPullRequests.test.tsx` tests
in-app opens for synced pull requests and external links for unsynced ones.

## Prior art

None found.
