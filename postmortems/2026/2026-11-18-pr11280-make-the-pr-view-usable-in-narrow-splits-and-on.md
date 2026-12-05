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
source: enriched
---

# fix(prs): make the PR view usable in narrow splits and on phones

[#11280](https://github.com/macro-inc/macro/pull/11280), merged 2026-11-18.

## Symptom

Opening Changes in a narrow PR split squeezed the PR header and diff. On phones the title and end of discussion could sit under chrome, and the Checks summary could hide a failure behind a pass count.

## Root cause

`ChangesSplit` used a generic host width below what the PR header required. The mobile content needed chrome insets, and the summary prioritized passes.

## Fix

The PR hosts specify a 560-pixel minimum so Changes opens as an overlay when both panes cannot fit. The PR view adds mobile offsets and surfaces failed and pending checks first.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-pr/browser-test/changes-split.browser.e2e.ts`, `apps/web/src/features/block-pr/browser-test/github-comments.browser.e2e.ts`, and `apps/web/src/features/block-pr/data/checks.test.ts` update narrow layout and checks coverage.

## Prior art

None found.
