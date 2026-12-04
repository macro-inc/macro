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
source: backfilled
---

# fix(tasks): keep a task's PR pill title readable on a phone

[#12713](https://github.com/macro-inc/macro/pull/12713), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On a phone, a task's pull request pill cut the PR title down to a character or two, because the title was the only part allowed to shrink while the `owner/repo#n` label and the line counts kept their full width. The title and repository now share one truncating run, the way a property pill's value truncates, so a narrow pill cuts the repository before the title; the line counts stay, and desktop is unchanged when everything fits. A backend-free browser test in the block-md suite checks both widths (`PullRequestPill` is exported for its fixture), and the web agent guide lists it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/browser-test/pr-pill.browser.e2e.ts`
- `apps/web/src/features/block-md/browser-test/pr-pill.html`
- `apps/web/src/features/block-md/browser-test/pr-pill.tsx`

## Prior art

_not recorded_
