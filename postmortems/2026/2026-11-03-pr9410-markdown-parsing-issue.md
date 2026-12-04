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
source: backfilled
---

# fix: markdown parsing issue

[#9410](https://github.com/macro-inc/macro/pull/9410), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

Some markdown content was not handled consistently when rendered.

## Fix

Process that content the same way everywhere before rendering it.

@coderabbitai ignore

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
