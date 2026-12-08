---
pr: 851
title: "fix(infra): append /app to posted feature url"
date: 2026-01-08
area: "infra"
crates: []
paths:
  - "js/app/scripts/preview/get-or-create-id.ts"
  - "js/app/scripts/preview/post-comment.ts"
  - "js/app/scripts/preview/preview.test.ts"
  - "js/app/vitest.config.ts"
severity: user-facing
source: enriched
---

# fix(infra): append /app to posted feature url

[#851](https://github.com/macro-inc/macro/pull/851), merged 2026-01-08.

## Symptom

The preview link posted on a pull request omitted the `/app` route.

## Root cause

`post-comment.ts` assembled the URL from only the preview host.

## Fix

`buildPreviewUrl` in `post-comment.ts` appends `/app`, and `buildCommentBody` posts that URL. `get-or-create-id.ts` extracts IDs from the host so both existing host-only links and new `/app` links can be reused.

## How it was found

_not recorded_

## Prevention

`js/app/scripts/preview/preview.test.ts` checks the posted URL and comment, ID extraction with and without `/app`, unmatched comments, and branch-name sanitization and truncation.

## Prior art

- [#847](https://github.com/macro-inc/macro/pull/847): Fixed the regular expression for reusing IDs from earlier preview comments.
