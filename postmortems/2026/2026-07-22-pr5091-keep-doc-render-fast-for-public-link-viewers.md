---
pr: 5091
title: "fix(tags): keep doc render fast for public-link viewers"
date: 2026-07-22
area: "tags"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/MarkdownEditor.tsx"
  - "apps/web/src/features/block-md/component/TitleEditor.tsx"
  - "apps/web/src/features/property/side-panel/properties/EntityPropertiesSection.tsx"
  - "apps/web/src/lib/core/auth/logout.ts"
  - "apps/web/src/lib/queries/client.ts"
  - "apps/web/src/lib/queries/properties/tags.ts"
severity: user-facing
source: backfilled
---

# fix(tags): keep doc render fast for public-link viewers

[#5091](https://github.com/macro-inc/macro/pull/5091), merged 2026-07-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Public-link docs with embedded tag-mention links took ~1 min to render for unauthenticated viewers: each mention fired an `ensureTagSet` 401 and the erroring tags query drove a Suspense remount/refetch loop that starved doc render. Viewers no longer provision/apply tags, `useTagsQuery` is auth-gated with `placeholderData` so it never suspense-loops (degrading to "Tags unavailable"), 401/403 aren't retried, and the tag-setup toast is suppressed on auth failure. Verified in an unauthenticated context: doc paints immediately, no loop, no toast.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
