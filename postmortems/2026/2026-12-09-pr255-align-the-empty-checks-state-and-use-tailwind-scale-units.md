---
pr: 255
title: "fix(pr): align the empty checks state and use Tailwind scale units"
date: 2026-12-09
area: "pr"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pr/AGENTS.md"
  - "apps/web/src/features/block-pr/component/PrLinks.tsx"
  - "apps/web/src/features/block-pr/component/sidepanel/PrAgentSessionsSection.tsx"
  - "apps/web/src/features/block-pr/hooks/usePrShare.tsx"
  - "apps/web/src/features/block-pr/views/PrDetail.test.ts"
  - "apps/web/src/features/block-pr/views/pr-page-top-bar.tsx"
  - "apps/web/src/features/block-pr/views/pr-page-view.tsx"
  - "apps/web/src/features/block-pr/views/pr-slim-bar.tsx"
  - "apps/web/src/features/block-pr/views/shared/pr-branch.tsx"
  - "apps/web/src/features/block-pr/views/shared/pr-changes.tsx"
  - "apps/web/src/features/block-pr/views/shared/pr-details.tsx"
  - "apps/web/src/features/block-pr/views/shared/pr-expandable-body.tsx"
  - "apps/web/src/features/block-pr/views/shared/pr-header.tsx"
  - "apps/web/src/features/block-pr/views/shared/pr-large-preview.tsx"
  - "apps/web/src/features/block-pr/views/shared/pr-loading-preview.tsx"
  - "apps/web/src/features/block-pr/views/shared/pr-merge-box.tsx"
  - "apps/web/src/features/block-pr/views/shared/pr-page-content.tsx"
  - "apps/web/src/features/block-pr/views/shared/pr-page.docs.tsx"
  - "apps/web/src/features/block-pr/views/shared/pr-phone-overview-preview.tsx"
  - "apps/web/src/features/block-pr/views/shared/pr-reviewers.tsx"
  - "apps/web/tests/functional/pr-page-large.spec.ts"
  - "apps/web/tests/functional/pr-page-large/fixture.tsx"
severity: user-facing
source: written
---

# fix(pr): align the empty checks state and use Tailwind scale units

[#255](https://github.com/macro-inc/macro-internal/pull/255).

## Symptom

In the pull request details column, the "No checks" empty state started 8px left of its "Checks" heading, while every other section's content lined up with its heading.

## Root cause

The checks list pulls its rows into the gutter with `-mx-2` so hover backgrounds reach the edge, and each check row adds `px-2` back. The empty-state row in `pr-details.tsx` sat inside the same list without that padding.

## Fix

The empty row adds `px-2` like the check rows. In the same change, arbitrary px values across `block-pr` moved to the spacing scale and radius tokens, with every value computing to the same size.

## How it was found

Code reading after the misalignment was noticed in the details column.

## Prevention

The large pull request functional fixture adds a details view of a pull request without checks, and `pr-page-large.spec.ts` checks that the empty state's left edge matches the heading's.

## Prior art

- [macro-inc/macro#7954](https://github.com/macro-inc/macro/pull/7954): a close button's inset differed from the header's because one layer added an extra offset; the same lesson applies when a container shifts its children into the gutter: every child has to add the inset back.
- [macro-inc/macro#629](https://github.com/macro-inc/macro/pull/629): earlier spacing and alignment fixes in compose and reply styling.
