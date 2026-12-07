---
pr: 11250
title: "fix(projects): fit project names on phones and in narrow lists"
date: 2026-11-18
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/components/entity-detail/EntityDetailTopBar.tsx"
  - "apps/web/src/features/projects/components/project-row.css"
  - "apps/web/src/features/projects/components/project-row.tsx"
  - "apps/web/src/features/projects/project-breadcrumb.tsx"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "apps/web/src/features/projects/project-top-bar.tsx"
  - "apps/web/src/features/projects/views/mobile/project-top-bar.tsx"
  - "apps/web/src/features/projects/views/project-top-bar.tsx"
  - "apps/web/src/features/tasks-view/components/TasksHeader.tsx"
  - "docs/agent-guide/tasks.md"
  - "rules/ast-grep/tsx-no-device-composition.yml"
severity: user-facing
source: enriched
---

# fix(projects): fit project names on phones and in narrow lists

[#11250](https://github.com/macro-inc/macro/pull/11250), merged 2026-11-18.

## Symptom

Phone project detail headers left very little room for the project name. Narrow desktop Projects lists still clipped headings and reserved space for the hidden Updated column.

## Root cause

The breadcrumb, editable icon, and extra header actions took space in the phone bar. The narrow row hid the timestamp cell without collapsing its track.

## Fix

`EntityDetailTopBar.tsx` and `project-breadcrumb.tsx` compact the back crumb and project icon, while the project action menu retains Share and Copy link. `project-row.tsx` and `project-row.css` use narrow icon headings and collapse the timestamp track.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#11228](https://github.com/macro-inc/macro/pull/11228): Updated touch Projects rows and tabs before the narrow-width follow-up.
