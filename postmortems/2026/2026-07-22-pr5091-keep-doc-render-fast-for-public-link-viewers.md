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
source: enriched
---

# fix(tags): keep doc render fast for public-link viewers

[#5091](https://github.com/macro-inc/macro/pull/5091), merged 2026-07-22.

## Symptom

Public-link documents containing tag mentions could take about a minute to render for signed-out viewers.

## Root cause

Tag mentions attempted to provision tags without edit access. The rejected tags query then caused a Suspense remount and refetch loop.

## Fix

Guard tag application on edit permission in the Markdown body and title editors. Gate `useTagsQuery` on authentication, use placeholder data and show a tags-unavailable state from `EntityPropertiesSection.tsx` when the query errors.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
