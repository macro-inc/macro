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
source: backfilled
---

# fix(block-pr): render GitHub comment markdown like GitHub

[#10697](https://github.com/macro-inc/macro/pull/10697), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

GitHub comments, and bot reviews from CodeRabbit in particular, mix Markdown with raw HTML. The PR block cleaned them up with a few regexes, which left most of that HTML on screen as text and flattened every collapsible section, so bot comments came out as long walls of tags. These are the GitHub features it didn't handle:

- `<details>`/`<summary>` sections, often nested. The cleanup removed the wrapper, so every section showed fully expanded.
- `<dl>`/`<dd>` wrappers and `<br>` spacing lines, which showed as raw tags.
- `<picture>`/`<source>`/`` icons, which showed as raw tags with long asset URLs.
- `<strong>` with attributes, `<code>`, `<a href>`, `<h6>`, `<sub>`/`<sup>` with attributes.
- Bracketed link destinations (`[text](<url>)`) and `<https://…>` autolinks.
- Badge images inside table cells.
- HTML marker comments and task-list items that start with a comment.

## Fix

This adds a GitHub Markdown plugin to `@macro-inc/lexical-core`:

- `normalizeGithubMarkdown` (`utils/github-markdown.ts`) rewrites GitHub's HTML into the Markdown our transformers already read. It leaves fenced code and code spans untouched. It drops icon-sized and badge images, keeping their alt text, and keeps content images. It also converts headings, rules, HTML lists, links and inline formats, and GitHub `> [!NOTE]` alerts.
- A details transformer (`transformers/details.ts`) imports `<details>` into the new `DetailsNode` and `DetailsSummaryNode`. It handles nesting, honors `open`, ignores tags quoted inside fenced code, and round-trips through export. It sits in every transformer set but does nothing in an editor that hasn't registered the nodes. So editors, services and SDK helpers keep `<details>` as plain text, as they did before.
- The new nodes are registered only in `StaticRenderNodeTypes`, which `StaticMarkdown` uses. The renderer draws them as native `<details>` elements with the rotating caret, and summaries get a 44px tap target on touch. The Markdown version counter is bumped to 11.0.
- GitHub quotes that hold headings, task lists or `<details>` (CodeRabbit's "Review skipped" notice) become `<blockquote>` blocks. The HTML blockquote transformer now also imports `<details>`.
- The PR timeline and the PR description use the normalizer instead of the old `cleanGithubMarkdown`.

A backend-free Playwright regression (`src/features/block-pr/browser-test`) runs CodeRabbit-shaped comments through the production `buildTimeline` and `GithubMessageView` on desktop and phone.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-pr/browser-test/README.md`
- `apps/web/src/features/block-pr/browser-test/fixtures.ts`
- `apps/web/src/features/block-pr/browser-test/github-comments.browser.e2e.ts`
- `apps/web/src/features/block-pr/browser-test/github-comments.html`
- `apps/web/src/features/block-pr/browser-test/github-comments.tsx`
- `apps/web/src/features/block-pr/browser-test/playwright.config.ts`
- `apps/web/src/features/block-pr/browser-test/proof/pr-10682-after-collapsed.png`
- `apps/web/src/features/block-pr/browser-test/proof/pr-10682-after-expanded.png`
- `apps/web/src/features/block-pr/browser-test/proof/pr-10682-before.png`
- `apps/web/src/features/block-pr/data/timeline.test.ts`
- `apps/web/src/features/block-pr/util/githubMarkdown.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/core/StaticMarkdown.test.tsx`
- `packages/lexical-core/tests/github-markdown.test.ts`

## Prior art

_not recorded_
