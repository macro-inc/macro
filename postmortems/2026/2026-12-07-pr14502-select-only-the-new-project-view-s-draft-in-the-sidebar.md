---
pr: 14502
title: "fix(projects): select only the new project view's draft in the sidebar"
date: 2026-12-07
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/features/tasks-view/components/TasksSidebar.tsx"
  - "docs/agent-guide/tasks.md"
  - "postmortems/2026/2026-12-07-pr14502-select-only-the-new-project-view-s-draft-in-the-sidebar.md"
severity: user-facing
source: written
---

# fix(projects): select only the new project view's draft in the sidebar

[#14502](https://github.com/macro-inc/macro/pull/14502), merged 2026-12-07.

## Symptom

Creating a project view, for example from an open project, opened the Projects
list with the new draft, but the sidebar also highlighted **All projects**. It
looked as though the user had been sent to All projects rather than to the new
view's draft.

## Root cause

`TasksNavigation` in `TasksSidebar.tsx` let a built-in project row step aside
only for a selected saved project view (`selectedId()`), not for a new one's
draft (`creating()`). Task drafts are covered by `savedViewActive`, which
includes the draft.

## Fix

Built-in project rows are no longer active while a saved project view or a new
view's draft is shown, matching task drafts. Opening the draft on the Projects
list is intended: a project view filters the projects list, so its draft is
edited there.

## How it was found

A bug report, then code reading of the project saved-view creation flow.

## Prevention

No automated test. The decision lives in the Tasks sidebar, which unit tests
may not mount or mock (FE-55, FE-76), and no backend-free browser fixture mounts
the Tasks sidebar with project saved views yet. The agent guide's saved-view
section now states that no built-in view stays highlighted beside a draft, so
manual checks cover it.

## Prior art

- #12489 (`2026-11-30-pr12489-navigate-out-of-saved-views-on-tab-selection.md`):
  build saved-view destinations explicitly so the route and draft state agree.
- #14371 (`2026-12-06-pr14371-close-a-deleted-project-s-split-instead-of-opening-a-second-projects-list.md`):
  a hard-coded Projects list destination ignored the pane's context.
