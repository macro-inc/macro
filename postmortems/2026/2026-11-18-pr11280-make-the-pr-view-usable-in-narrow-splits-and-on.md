---
pr: 11280
title: "fix(prs): make the PR view usable in narrow splits and on phones"
date: 2026-11-18
area: "prs"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-pr/browser-test/README.md"
  - "apps/web/src/features/block-pr/browser-test/changes-split.browser.e2e.ts"
  - "apps/web/src/features/block-pr/browser-test/changes-split.html"
  - "apps/web/src/features/block-pr/browser-test/changes-split.tsx"
  - "apps/web/src/features/block-pr/browser-test/fixtures.ts"
  - "apps/web/src/features/block-pr/browser-test/github-comments.browser.e2e.ts"
  - "apps/web/src/features/block-pr/component/GithubMessageView.tsx"
  - "apps/web/src/features/block-pr/data/checks.test.ts"
  - "apps/web/src/features/block-pr/data/checks.ts"
  - "apps/web/src/features/block-pr/side-panel/github-pull-request.tsx"
  - "apps/web/src/features/block-pr/util/pr-layout.ts"
  - "apps/web/src/features/block-pr/views/PrDetail.tsx"
  - "apps/web/src/features/changes/README.md"
  - "apps/web/src/features/changes/core/layout.ts"
  - "apps/web/src/features/changes/primitives/create-changes-narrow.ts"
  - "apps/web/src/features/changes/views/ChangesSplit.tsx"
  - "apps/web/src/features/reviews-view/components/ReviewsPrDetail.tsx"
  - "apps/web/src/features/reviews-view/core/reviews-board.ts"
  - "docs/agent-guide/pull-requests.md"
severity: user-facing
source: backfilled
---

# fix(prs): make the PR view usable in narrow splits and on phones

[#11280](https://github.com/macro-inc/macro/pull/11280), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

A pull request is usually open in a split, and opening Changes there made a split of that split: the PR kept 320px, too narrow for its own header (the file menu and actions drew over each other), and the diff got the rest, with side-by-side columns of about 200px. On a phone the PR's title started under the floating header bars and the end of the discussion sat behind the dock. The Checks section summed up only passes, so a PR with a failing check read "26 passed".

## Fix

- **Changes in a narrow PR split.** `ChangesSplit` takes a `hostMinWidth`: the narrowest its host stays usable beside the pane. Both PR hosts (the Reviews PR view and the standalone PR view) pass 560px, what the PR header's title, file menu and review actions need. A PR split no wider than that plus the pane's 400px minimum (960px) opens Changes over the PR, as every host already did at 720px or narrower, instead of nesting it. Beside the PR, the divider stops at 560px. Agent sessions keep the 320px default, so nothing moves for them.
- **Checks summary.** The PR side panel's Checks summary leads with failed and pending counts, and failed checks list first, then pending ones, each in GitHub's order. "Failed" is the set of conclusions the Reviews board's Failing column already counts (`failure`, `timed_out`, `cancelled`, `action_required`, `startup_failure`); the board and the panel now read that one set, and the status icon follows it.
- **Phone insets.** The PR detail body pads by the touch content insets, as other full-frame views do.
- **Review comment headers.** An inline review comment's author name keeps its width (up to 60% of the header) and its long file-path badge truncates instead; on a phone the path had cut the name to its first letter.
- **Coverage.** `changes-split.browser.e2e.ts` in the PR browser suite mounts the real `ChangesSplit` and Changes pane with the PR's minimum width over an in-memory changeset at 800, 1100 and 1600px and on a phone; the 800 and 1100 cases fail on `main`. The existing comments test now uses a long file path and checks the author's name is not cut; it fails without the header change. `data/checks.test.ts` covers the summary, the failing set and the order.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-pr/browser-test/README.md`
- `apps/web/src/features/block-pr/browser-test/changes-split.browser.e2e.ts`
- `apps/web/src/features/block-pr/browser-test/changes-split.html`
- `apps/web/src/features/block-pr/browser-test/changes-split.tsx`
- `apps/web/src/features/block-pr/browser-test/fixtures.ts`
- `apps/web/src/features/block-pr/browser-test/github-comments.browser.e2e.ts`
- `apps/web/src/features/block-pr/data/checks.test.ts`

## Prior art

_not recorded_
