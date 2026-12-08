---
pr: 13775
title: "fix(projects): toast and leave at once when a project's page deletes it"
date: 2026-12-04
area: "projects"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/projects/AGENTS.md"
  - "apps/web/src/features/projects/context/projects-context.tsx"
  - "apps/web/src/features/projects/primitives/delete-shown-project.test.ts"
  - "apps/web/src/features/projects/primitives/delete-shown-project.ts"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "apps/web/src/features/projects/queries/project-sources.test.ts"
  - "apps/web/src/features/projects/queries/project-sources.ts"
  - "apps/web/src/lib/core/util/within-budget.ts"
  - "apps/web/src/lib/queries/email/mailbox-state.ts"
  - "docs/agent-guide/tasks.md"
  - "postmortems/2026/2026-12-04-pr13775-toast-and-leave-at-once-when-a-project-s-page-deletes-it.md"
severity: user-facing
source: written
---

# fix(projects): toast and leave at once when a project's page deletes it

[#13775](https://github.com/macro-inc/macro/pull/13775), merged 2026-12-04.

## Symptom

Deleting a project from its own title menu emptied the page before the
"Deleted" toast and the page leaving: the dialog closed, the title became
"Project" over a loading skeleton ("Loading project"), and in most deletes
"Project unavailable" showed for one to seven seconds. "Deleted" came 3 to 9
seconds after the confirm on dev, against about half a second for a document.

## Root cause

The project delete command resolved only after the refresh behind it
(`refreshProjectQueries`, awaited in the delete mutation's `onSuccess`), though
the server answers the delete in well under a second. That refresh, and the
delete's Soup update, put the page's project read back to pending, then
answered not found, while the command was still out. The page's project source
reads nothing for either, so its `Switch` showed the content skeleton and then
`ProjectUnavailable`, and the toast and the leave waited for the refresh.

## Fix

The page's own delete (`commands.delete`) resolves when the server answers and
starts the refresh without waiting for it, as a document's delete does, so the
dialog toasts `Deleted` and the page leaves at once; cached Search drops the
project then, and again once the refresh lands. Before it resolves, the delete
drops the project's record from the GraphQL cache (`deleteRecords`), as the
server's own cache deletion does when it reaches the tab. It waits for the drop
only while the cache engine is open and for at most a second, since a write has
no deadline in a busy or stuck engine, and skips a paused cache; the
`project.delete` span records a refused delete and the drop's outcome. The
server's deletion arrives after the page has left, and until then the Projects
list it leaves to served its cached page with the project still in it, for as
long as its own read took (5 to 8 seconds throttled), where the slower leave
had found the list unloaded. List rows' `deleteMany` still waits for its
refresh. The page also wraps its
project source and its delete in `createShownProjectDeleteHold`: from the
confirm it keeps the project it shows, with no loading or error, until
`leaveDeletedProject` settles, so the re-read never empties the page while it
leaves. A refused delete lets go at once, so the dialog shows its error over
what the source reads.

## How it was found

"Project unavailable" was seen once in three runs while verifying #13759 on
dev; a later check of #13759 on dev saw it in five of six deletes, and
deleting throwaway projects, throttled and not, showed the skeleton every time.
The stale Projects list row was found on this PR's preview, deleting a project
opened from its link with the network throttled; main's slower leave showed
the list loading instead.

## Prevention

`project-sources.test.ts` holds the refresh open and checks the page's delete
answers before it lands, with the project dropped from Search, that the answer
waits for the cache to drop the project's record, that a cache that cannot
drop it, is still opening, is paused, or takes longer than a second does not
hold the answer, and that a refused delete rejects without a refresh or a
cache drop; it fails while the delete waits for its refresh, answers before
the cache drop, or waits on the drop without a deadline. `delete-shown-project.test.ts`
puts the page's source through a pending re-read and a not-found answer and
checks the hold still reads the project, and that a refused delete, another
project, or a project the page has left holds nothing. The page's wiring has no
unit test, since that needs the whole project view; it was checked on the PR
preview.

## Prior art

- #13759: the title menu's delete takes the id before sending, since the
  delete's update can dispose it; this removes the gap that update left before
  the page leaves.
- #13573: a calendar delete keeps the event off the week while the delete is
  out; the same rule of showing the outcome the user asked for while the
  request is in flight.
- #8803: a deleted email draft leaves before the server settles; the project
  page leaves once the server answers, as a document's page toasts.
