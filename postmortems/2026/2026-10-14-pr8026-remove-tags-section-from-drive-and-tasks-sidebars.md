---
pr: 8026
title: "fix(sidebar): remove tags section from drive and tasks sidebars"
date: 2026-10-14
area: "sidebar"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/core/types.ts"
  - "apps/web/src/features/drive-view/filters/use-drive-filters.test.tsx"
  - "apps/web/src/features/drive-view/primitives/drive-route-state.ts"
  - "apps/web/src/features/drive-view/primitives/drive-state.ts"
  - "apps/web/src/features/drive-view/queries/drive-databases.test.ts"
  - "apps/web/src/features/drive-view/views/drive-sidebar.tsx"
  - "apps/web/src/features/tasks-view/components/TasksControls.tsx"
  - "apps/web/src/features/tasks-view/components/TasksSidebar.tsx"
  - "apps/web/src/features/tasks-view/tour.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "docs/AGENT_GUIDE/tasks.md"
  - "docs/AGENT_GUIDE/view-tours.md"
severity: user-facing
source: backfilled
---

# fix(sidebar): remove tags section from drive and tasks sidebars

[#8026](https://github.com/macro-inc/macro/pull/8026), merged 2026-10-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

MACRO-3854. Removes the collapsible **Tags** section from the Drive and Tasks inner sidebars. Tag filtering is already in each view's **Filter** menu (Tags submenu), so the sidebar section was redundant (from Valentina's feedback).

- **Drive:** `DriveSidebarContent` no longer renders `SidebarTagsSection`. The narrow-layout navigation menu reuses this component, so the section is gone there too. Also removed the unused `tagsOpen` field from Drive's saved view state, plus its setter and default. An old saved entry that still has the field is just ignored.
- **Tasks:** `TasksSidebar` no longer renders the section. The Tasks feature tour's third step ("Keep tasks organized with tags") pointed at that section, so it now targets the Filter button in the list header (`TASKS_TOUR.tags` became `TASKS_TOUR.filter`), with updated copy.
- Email and Calls keep their sidebar Tags sections. `SidebarTagsSection` is unchanged.
- Updated the agent guides (`tasks.md`, `surfaces.md`, `view-tours.md`) to match.

## How it was found

_not recorded_

## Prevention

- `bun type-check` passes. `just check` is clean (its one ast-grep warning is about an existing import in `drive-route-state.ts`).
- Vitest: drive-view, tasks-view, tours, and `SidebarTagsSection` suites pass (25 files, 120 tests).
- Real browser on the Cursor Cloud local stack, with a new user and a `Demo` tag:
  - The Tasks sidebar shows New task, My Tasks, All Tasks, Created by me, Projects, and My projects. No Tags section.
  - The Drive sidebar shows New, My Files, Recent, Shared with me, Favorites, and Folders. No Tags section.
  - Both Filter menus still list the tags. In Drive, applying `Demo` from the Filter menu filters the list and clearing it restores the list. No related console errors.
  - Tasks tour step 3: the Filter button is outlined and the card is anchored directly beside it. The VM browser reports `pointer: none`, which hides all tours, so I relaxed `ViewTour`'s desktop media query locally for this check only. That change is not committed.

[Tasks sidebar without Tags section](https://cursor.com/agents/bc-2b3261b5-1d23-41ce-9464-55a42b2242b9/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Ftasks-sidebar-no-tags.png)
[Drive sidebar without Tags section](https://cursor.com/agents/bc-2b3261b5-1d23-41ce-9464-55a42b2242b9/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fdrive-sidebar-no-tags.png)
[Tasks Filter menu with Tags submenu](https://cursor.com/agents/bc-2b3261b5-1d23-41ce-9464-55a42b2242b9/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Ftasks-filter-tags.png)
[Drive Filter menu with Tags submenu](https://cursor.com/agents/bc-2b3261b5-1d23-41ce-9464-55a42b2242b9/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fdrive-filter-tags.png)
[Tasks tour step 3 anchored on the Filter button](https://cursor.com/agents/bc-2b3261b5-1d23-41ce-9464-55a42b2242b9/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Ftasks-tour-filter-step.png)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-2b3261b5-1d23-41ce-9464-55a42b2242b9?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-2b3261b5-1d23-41ce-9464-55a42b2242b9&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
