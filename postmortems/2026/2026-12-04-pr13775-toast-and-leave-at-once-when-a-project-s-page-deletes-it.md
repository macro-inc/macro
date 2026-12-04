---
pr: 13775
title: "fix(projects): keep a project's page in place while its delete is out"
date: 2026-12-04
area: "projects"
crates:
  - "docs"
  - "web"
paths:
  - "apps/web/src/features/projects/AGENTS.md"
  - "apps/web/src/features/projects/primitives/delete-shown-project.test.ts"
  - "apps/web/src/features/projects/primitives/delete-shown-project.ts"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "docs/agent-guide/tasks.md"
  - "postmortems/2026/2026-12-04-pr13775-keep-a-project-s-page-in-place-while-its-delete-is-out.md"
severity: user-facing
source: written
---

# fix(projects): keep a project's page in place while its delete is out

[#13775](https://github.com/macro-inc/macro/pull/13775), merged YYYY-MM-DD.

## Symptom

Deleting a project from its own title menu emptied the page before the
"Deleted" toast and the page leaving: the dialog closed, the title became
"Project" over a loading skeleton, and sometimes "Project unavailable"
showed. It lasted about a second on dev and several on a slow connection.

## Root cause

The project delete command resolves only after the refresh that drops the
project (`refreshProjectQueries`, awaited in the mutation's `onSuccess`). That
refresh puts the page's project read back to pending, then answers not found,
while the delete is still out. The page's project source reads nothing for
either, so its `Switch` showed the content skeleton and then
`ProjectUnavailable`, and the header lost the title menu and its dialog, until
the delete returned and the page left through `leaveDeletedProject`. A document's page has no such gap: its delete dialog
stays busy over the document until the delete returns, then it toasts and
leaves in one step.

## Fix

The page wraps its project source and its delete command in
`createShownProjectDeleteHold`. When the page's own delete starts, it keeps the
project and properties it shows, and reports no loading or error, so the header
and the dialog's pending Delete stay in place. After a finished delete it keeps
holding until `leaveDeletedProject` settles, then lets go, so a page that is
reused for that project later (a preview) reads it as gone; a refused delete
lets go at once, so the dialog shows its error over what the source reads. The
hold applies only while the page still shows that project.

## How it was found

"Project unavailable" was seen once in three runs while verifying #13759 on
dev. Deleting throwaway projects on dev, throttled and not, showed the
skeleton every time.

## Prevention

`delete-shown-project.test.ts` puts the page's source through a delete's
pending re-read and not-found answer and checks the hold still reads the
project, with no loading or error, and that a refused delete, another project,
or a deleted project the page has left holds nothing; it fails without the
hold. The page's wiring of the hold (`project-detail.tsx`) has no unit test,
since that needs the whole project view; it was checked on the PR preview.

## Prior art

- #13759: the title menu's delete takes the id before sending, since the
  refresh that drops the project disposes it; this keeps the page from showing
  that refresh before the delete returns.
- #13573: a calendar delete keeps the event off the week while the delete is
  out; the same rule of showing the outcome the user asked for while the
  request is in flight.
- #8803: a deleted email draft leaves before the server settles; the document
  precedent here holds instead, so the project page follows that.
