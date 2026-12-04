---
pr: 7974
title: "fix(pr-mention): keep PR mentions a fixed height in channels"
date: 2026-10-13
area: "pr-mention"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/PullRequestMention.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/pr-mention.html"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/pr-mention.tsx"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: enriched
---

# fix(pr-mention): keep PR mentions a fixed height in channels

[#7974](https://github.com/macro-inc/macro/pull/7974), merged 2026-10-13.

## Symptom

Pull request mentions could shift channel messages after mounting or wrap onto several lines.

## Root cause

The inline chip wrapped long titles and replaced its loading text or URL-only label with a wider resolved title.

## Fix

In `PullRequestMention.tsx`, the chip is a single line with a truncated title and visible PR number. It renders a stable label while loading and reserves width up front for URL-only mentions.

## How it was found

_not recorded_

## Prevention

`PullRequestMention.test.tsx` and the adjacent `browser-test/pr-mention.tsx` fixture cover chip rendering and layout.

## Prior art

- [#7956](https://github.com/macro-inc/macro/pull/7956): The earlier pull request mention change this layout fix follows.
