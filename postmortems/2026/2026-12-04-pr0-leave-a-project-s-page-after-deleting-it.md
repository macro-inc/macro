---
pr: 0
title: "fix(projects): leave a project's page after deleting it from its title menu"
date: 2026-12-04
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/project-back-navigation.ts"
  - "apps/web/src/components/app/split-layout/tests/project-back-navigation.test.ts"
  - "apps/web/src/features/projects/primitives/delete-shown-project.test.ts"
  - "apps/web/src/features/projects/primitives/delete-shown-project.ts"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "apps/web/src/features/projects/project-title-menu.tsx"
  - "apps/web/src/features/tasks-view/route-views.tsx"
severity: user-facing
source: written
---

# fix(projects): leave a project's page after deleting it from its title menu

[#0](https://github.com/macro-inc/macro/pull/0), merged YYYY-MM-DD.

## Symptom

Deleting a project from its own title menu (desktop, in a split, and on a
phone) left the page on "Project unavailable" with no "Deleted" toast, and
reported `Stale read from <Show>.` under the projects surface.

## Root cause

The project delete command awaits the refresh that drops the project before it
resolves. That refresh makes the header's non-keyed `<Show>` false, disposing
the title menu, and the menu then read `props.project.id` after the `await` to
decide whether to leave. The read threw, so the page's `onDelete` never ran.
Its route fallback also pushed the Tasks route, which would have left the
deleted project one Back away.

## Fix

The delete (`createShownProjectDelete`) takes the project id and the leave
callback before sending and reads nothing of the project afterwards; on success
the menu shows the shared "Deleted" toast and hands the id to the page. The
page, if it still shows that project, goes back the way the project's own Back
does, or to the Projects list with nothing before it, and removes the project's
entries from the pane's history so Back and Forward never reopen it
(`leaveDeletedProject`). Previews keep their own close.

## How it was found

Reproduced on dev from the task report: a throwaway project deleted from its
title menu stayed on the unavailable page with the stale read in the console.

## Prevention

`delete-shown-project.test.ts` mounts the delete under a real non-keyed
`<Show>` whose project disappears during the delete, which fails with the old
post-await read. `project-back-navigation.test.ts` drives the real split
router and checks where the pane lands and that no entry still shows the
deleted project.

## Prior art

- #322: deleted items are filtered out of split histories so Back never opens
  them; the project page now does the same for its own entries.
- #13063: a stale read from a non-keyed `<Match>` after an update; capture what
  you need before the update, as this delete now does.
- #13657: a post-action exit on phones goes through one helper; the project
  page leaves through `leaveDeletedProject` everywhere.
- #10742, #11097: a deleted or missing project reads as unavailable or null,
  which is why the page fell back to "Project unavailable".
