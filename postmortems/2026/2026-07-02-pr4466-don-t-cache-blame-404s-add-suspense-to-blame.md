---
pr: 4466
title: "fix: don't cache blame 404s + add suspense to blame"
date: 2026-07-02
area: "repo"
crates: []
paths:
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/blame-tooltip/BlameTooltip.tsx"
  - "js/app/packages/queries/blame.ts"
severity: user-facing
source: enriched
---

# fix: don't cache blame 404s + add suspense to blame

[#4466](https://github.com/macro-inc/macro/pull/4466), merged 2026-07-02.

## Symptom

A missing blame lookup was cached as a successful empty result.

## Root cause

`useNodeBlameQuery` returned null on a failed fetch, and the blame tooltip was rendered without a local Suspense boundary.

## Fix

Use `useQuery` in `blame.ts`, throw on a failed lookup, and disable retries. Wrap `BlameTooltip` in Suspense inside `MarkdownEditor.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
