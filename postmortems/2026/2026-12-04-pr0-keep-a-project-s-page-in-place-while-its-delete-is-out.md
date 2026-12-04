---
pr: 0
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
  - "postmortems/2026/2026-12-04-pr0-keep-a-project-s-page-in-place-while-its-delete-is-out.md"
severity: user-facing
source: written
---

# fix(projects): keep a project's page in place while its delete is out

[#0](https://github.com/macro-inc/macro/pull/0), merged YYYY-MM-DD.

## Symptom

Deleting a project from its own title menu could show "Project unavailable"
in the page for a moment before the "Deleted" toast and the page leaving; on
a slow connection the unavailable page stayed for seconds.

## Root cause

The project delete command resolves only after the refresh that drops the
project (`refreshProjectQueries`, awaited in the mutation's `onSuccess`). That
refresh makes the page's project source read nothing, with a not-found error,
while the delete is still out, so the page's `Switch` fell through to
`ProjectUnavailable` until the delete returned and the page left through
`leaveDeletedProject`. A document's page has no such gap: its delete dialog
stays busy over the document until the delete returns, then it toasts and
leaves in one step.

## Fix

The page wraps its project source and its delete command in
`createShownProjectDeleteHold`. When the page's own delete starts, it keeps the
project and properties it shows, and reports no error or loading, until the
delete returns; after a finished delete it keeps holding while the page leaves,
and a refused delete lets go so the dialog shows its error over what the
source reads. The hold applies only while the page still shows that project.

## How it was found

Seen once in three runs while verifying #13759 on dev, then reproduced with
the network throttled.

## Prevention

`delete-shown-project.test.ts` drops the project from the page's source while
the delete is out and checks the page still reads it, with no error, and that a
refused delete or another project in the page holds nothing.

## Prior art

- #13759: the title menu's delete takes the id before sending, since the
  refresh that drops the project disposes it; this keeps the page from showing
  that refresh before the delete returns.
- #13573: a calendar delete keeps the event off the week while the delete is
  out; the same rule of showing the outcome the user asked for while the
  request is in flight.
- #8803: a deleted email draft leaves before the server settles; the document
  precedent here holds instead, so the project page follows that.
