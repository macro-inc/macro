---
pr: 9201
title: "fix(projects): collapse section tabs to icons in narrow splits"
date: 2026-10-30
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/components/entity-detail/EntityDetailTopBar.tsx"
  - "apps/web/src/features/crm/browser-test/mobile-insets.tsx"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "apps/web/src/lib/i18n/locales/en/tabs.ts"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(projects): collapse section tabs to icons in narrow splits

[#9201](https://github.com/macro-inc/macro/pull/9201), merged 2026-10-30.

## Symptom

The project header's Overview and Tasks tabs could shrink or clip under Share on narrow splits and phones.

## Root cause

`EntityDetailTopBar` let the tabs shrink inside a scrolling wrapper as header space decreased.

## Fix

The component measures its own width and switches to icon-only tabs with tooltips below the compact breakpoint. The tabs keep their width and the breadcrumb can truncate.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
