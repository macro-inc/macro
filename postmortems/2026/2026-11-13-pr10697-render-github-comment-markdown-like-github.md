---
pr: 10697
title: "fix(block-pr): render GitHub comment markdown like GitHub"
date: 2026-11-13
area: "block-pr"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-pr/browser-test/README.md"
  - "apps/web/src/features/block-pr/browser-test/fixtures.ts"
  - "apps/web/src/features/block-pr/browser-test/github-comments.browser.e2e.ts"
  - "apps/web/src/features/block-pr/browser-test/github-comments.html"
  - "apps/web/src/features/block-pr/browser-test/github-comments.tsx"
  - "apps/web/src/features/block-pr/browser-test/playwright.config.ts"
  - "apps/web/src/features/block-pr/browser-test/proof/pr-10682-after-collapsed.png"
  - "apps/web/src/features/block-pr/browser-test/proof/pr-10682-after-expanded.png"
  - "apps/web/src/features/block-pr/browser-test/proof/pr-10682-before.png"
  - "apps/web/src/features/block-pr/data/timeline.test.ts"
  - "apps/web/src/features/block-pr/data/timeline.ts"
  - "apps/web/src/features/block-pr/util/githubMarkdown.test.ts"
  - "apps/web/src/features/block-pr/util/githubMarkdown.ts"
  - "apps/web/src/features/block-pr/views/PrDetail.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/version.ts"
  - "packages/lexical-core/AGENTS.md"
  - "packages/lexical-core/index.ts"
  - "packages/lexical-core/node-list.ts"
  - "packages/lexical-core/nodes/DetailsNode.ts"
  - "packages/lexical-core/tests/github-markdown.test.ts"
  - "packages/lexical-core/transformers/classedBlock.ts"
  - "packages/lexical-core/transformers/details.ts"
  - "packages/lexical-core/transformers/index.ts"
  - "packages/lexical-core/utils/github-markdown.ts"
severity: user-facing
source: enriched
---

# fix(block-pr): render GitHub comment markdown like GitHub

[#10697](https://github.com/macro-inc/macro/pull/10697), merged 2026-11-13.

## Symptom

GitHub PR comments could display raw HTML and expand every collapsed section into the timeline.

## Root cause

The PR block used regex cleanup that removed details wrappers and left many HTML constructs unhandled.

## Fix

`lexical-core/utils/github-markdown.ts` normalizes GitHub comment HTML for the Markdown transformers while preserving code blocks and inline code. The details transformer preserves collapsible sections, and the PR block renders through the shared plugin.

## How it was found

_not recorded_

## Prevention

`packages/lexical-core/tests/github-markdown.test.ts`, `StaticMarkdown.test.tsx`, and `apps/web/src/features/block-pr/browser-test/github-comments.browser.e2e.ts` cover normalization, rendering, and collapsed sections.

## Prior art

None found.
