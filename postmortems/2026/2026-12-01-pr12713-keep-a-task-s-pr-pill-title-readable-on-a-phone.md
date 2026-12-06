---
pr: 12713
title: "fix(tasks): keep a task's PR pill title readable on a phone"
date: 2026-12-01
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-md/browser-test/pr-pill.browser.e2e.ts"
  - "apps/web/src/features/block-md/browser-test/pr-pill.html"
  - "apps/web/src/features/block-md/browser-test/pr-pill.tsx"
  - "apps/web/src/features/block-md/component/InlineTaskGithubPullRequests.tsx"
severity: user-facing
source: enriched
---

# fix(tasks): keep a task's PR pill title readable on a phone

[#12713](https://github.com/macro-inc/macro/pull/12713), merged 2026-12-01.

## Symptom

On a phone, a task's pull request pill could shorten its title to one or two characters.

## Root cause

In `InlineTaskGithubPullRequests.tsx`, only the title could shrink. The repository label and line counts used their full widths.

## Fix

Place the title and repository in one truncating run so the repository is clipped before the title. Keep the line counts and the full label where space permits.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-md/browser-test/pr-pill.browser.e2e.ts` covers phone and desktop widths.

## Prior art

None found.
