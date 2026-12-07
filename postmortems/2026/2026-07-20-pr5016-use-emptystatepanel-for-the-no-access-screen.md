---
pr: 5016
title: "fix(docs): use EmptyStatePanel for the no-access screen"
date: 2026-07-20
area: "docs"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/AccessErrorViews/Unauthorized.tsx"
  - "apps/web/src/lib/design/empty-state-no-access.svg"
severity: user-facing
source: enriched
---

# fix(docs): use EmptyStatePanel for the no-access screen

[#5016](https://github.com/macro-inc/macro/pull/5016), merged 2026-07-20.

## Symptom

The no-access screen for documents looked inconsistent with other empty states.

## Root cause

The `Unauthorized` view used its own centered icon and paragraph markup.

## Fix

Use `EmptyStatePanel` in `apps/web/src/lib/core/component/AccessErrorViews/Unauthorized.tsx` with a dedicated no-access graphic. This uses the shared empty-state layout.

## How it was found

A user reported that the document no-access screen needed a styling update.

## Prevention

No new regression test added.

## Prior art

None found.
