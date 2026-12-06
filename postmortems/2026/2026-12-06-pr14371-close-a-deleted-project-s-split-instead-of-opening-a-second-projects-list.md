---
pr: 14371
title: "fix(projects): close a deleted project's split instead of opening a second Projects list"
date: 2026-12-06
area: "projects"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/project-back-navigation.ts"
  - "apps/web/src/components/app/split-layout/tests/project-back-navigation.test.ts"
  - "apps/web/src/features/projects/AGENTS.md"
  - "apps/web/src/lib/split-router/README.md"
  - "apps/web/src/lib/split-router/index.ts"
  - "apps/web/src/lib/split-router/router/pane-list.ts"
  - "apps/web/src/lib/split-router/router/types.ts"
  - "apps/web/src/lib/split-router/tests/router.test.ts"
  - "docs/agent-guide/tasks.md"
  - "postmortems/2026/2026-12-06-pr14371-close-a-deleted-project-s-split-instead-of-opening-a-second-projects-list.md"
severity: user-facing
source: written
---

# fix(projects): close a deleted project's split instead of opening a second Projects list

[#14371](https://github.com/macro-inc/macro/pull/14371), not yet merged.

## Symptom

A project opened in a split beside the Projects list (Shift-click a row) and
deleted from its title menu turned its split into a second Projects list, so
the screen showed the same list twice.

## Root cause

`leaveDeletedProject` (#13759) leaves the way the page's Back does and, when
nothing came before the project in its split, replaces that split with the
Projects list. That fallback was written for a lone split, which must show
something; it never asked whether other splits were open, and Shift-click
opens a split whose history starts at the project.

## Fix

When nothing came before the project and other splits are open beside it, the
split closes through the router's own close. A split in a background tab keeps
the Projects list fallback, since removing a parked pane would keep its tab
from showing again. A closed pane's entries are not reached by
`removeEntries`, which keeps at least one entry per pane, so the close takes
two new options: `replace` overwrites the browser entry that showed the pane,
and `forget` drops the pane's entries showing the project, so the browser's
Back passes over earlier entries showing it, also after a reload. As with
`removeEntries`, a browser entry the pane's own Back had already left behind
holds an id no pane has, so only the session's skip covers it and a reload
lets it through.

## How it was found

Found on dev while checking an earlier project delete fix. A review of the
first version found the background-tab and reload cases.

## Prevention

`project-back-navigation.test.ts` deletes a project opened beside the Projects
list and checks one pane is left showing the list, also after the browser's
Back and Forward, and that every browser entry showing the project holds a
forgotten pane entry id, the id check a reload makes (also after switching its
section or moving the other split first). It
also checks a split in a background tab can show again. A router test checks
`close` with `replace` adds no browser entry.

## Prior art

- #13759: added `leaveDeletedProject` and its Projects-list fallback with no check for other splits.
- #13775: the page leaves at once while the project record is being dropped; the close reads nothing of the project.
- #13781: browser Back and Forward pass over removed entries; only forgotten ids outlive a reload, so a closed pane's entries need forgetting too.
- #322: history pruning across splits is separate from choosing what the split shows next.
- #9185: a lone split has no close, so the close applies only when other splits are open.
