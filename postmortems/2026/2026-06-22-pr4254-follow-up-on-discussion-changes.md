---
pr: 4254
title: "fix(md): follow up on discussion changes"
date: 2026-06-22
area: "md"
crates: []
paths:
  - "js/app/packages/block-md/comments/documentDiscussionSource.ts"
  - "js/app/packages/block-md/component/DocumentDiscussion.tsx"
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
  - "js/app/packages/block-md/component/Notebook.tsx"
  - "js/app/packages/core/comments/discussion/Discussion.tsx"
  - "js/app/packages/core/constant/featureFlags.ts"
severity: user-facing
source: enriched
---

# fix(md): follow up on discussion changes

[#4254](https://github.com/macro-inc/macro/pull/4254), merged 2026-06-22.

## Symptom

The markdown discussion section had excess space above its header.

## Root cause

`Discussion` combined a top section margin of `mt-8` with `pt-2` on the heading row.

## Fix

`js/app/packages/core/comments/discussion/Discussion.tsx` reduces the section margin to
`mt-3`. It removes the heading row's extra top padding.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
