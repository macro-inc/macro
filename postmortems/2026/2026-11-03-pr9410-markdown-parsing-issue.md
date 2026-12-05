---
pr: 9410
title: "fix: markdown parsing issue"
date: 2026-11-03
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/HtmlRender.tsx"
severity: user-facing
source: enriched
---

# fix: markdown parsing issue

[#9410](https://github.com/macro-inc/macro/pull/9410), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

`HtmlRender` assigned raw HTML directly to `innerHTML`.

## Fix

Memoize the result of `sanitizeEmailHtml` in `HtmlRender.tsx`. Assign the sanitized result when rendering the decorator.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
