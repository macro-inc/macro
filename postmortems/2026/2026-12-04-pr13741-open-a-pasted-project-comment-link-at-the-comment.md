---
pr: 13741
title: "fix(projects): open a pasted project comment link at the comment"
date: 2026-12-04
area: "projects"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/projects.mdx"
  - "apps/web/src/components/app/split-layout/split-router/app-middleware.ts"
  - "apps/web/src/components/app/split-layout/split-router/legacy-route.test.ts"
  - "apps/web/src/components/app/split-layout/split-router/legacy-route.ts"
  - "apps/web/src/components/app/split-layout/split-router/mention-links.ts"
  - "apps/web/src/features/projects/open-project.ts"
  - "apps/web/src/features/projects/project-collaboration.tsx"
  - "apps/web/src/features/projects/project-content.ts"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/BlockLink.tsx"
  - "apps/web/src/lib/split-router/index.ts"
  - "apps/web/src/routes/routes.ts"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/tasks.md"
  - "postmortems/2026/2026-12-04-pr13741-open-a-pasted-project-comment-link-at-the-comment.md"
severity: user-facing
source: written
---

# fix(projects): open a pasted project comment link at the comment

[#13741](https://github.com/macro-inc/macro/pull/13741), merged 2026-12-04.

## Symptom

A link to a comment in a project's discussion (a comment's Copy link, or the
address bar while the project shows the comment), pasted into a document or
composer, stayed a plain link. It never became a project mention, so it could
not open the project at the comment from the editor.

## Root cause

#8675 made `legacyContentRoute.toReference` return nothing for a project route
naming a discussion, on purpose: a project mention opened the project only, so
a mention would have dropped the comment. `projectDetailRoute.toReference`
ignored its search, so `/tasks/projects/<id>/overview?s0.project.discussionId=…`
pasted as a mention of the project without the comment. `openDocument` sent
every `initiative` mention through `openWithSplit`, whose app middleware
redirects to the project and drops the mention's params.

## Fix

Both project routes resolve to a project mention carrying `comment_id`
(`projectReference` in `routes.ts`). The paste resolver hands a route the
search of the pane the link names at the first position, as navigation
does, so a link with several panes reads its own pane's discussion.
`openDocument` opens an `initiative` mention through `openProject`, the shared
opener notifications and reply targets use, which lands on the comment,
retargets a split already showing the project and honours shift-click.
`mentionsAccessories` gives a project comment mention the **Comment** note
task comment mentions have. The mention's hover card opens split content, not
`openDocument`: `resolveContentLocation` now turns a project's `comment_id`
into its discussion search (as `withCrmCommentTarget` does for records), the
Tasks redirect keeps the entry's search, and the card's Copy link copies the
project's own comment link (`projectCommentUrl`). A discussion id that is not a
message id is ignored.

## How it was found

A dev walk of comment notifications pasted a project comment link into a
document.

## Prevention

`legacy-route.test.ts` resolves both link forms with a comment, a multi-pane
link whose comment sits in its second pane, a multi-pane link whose other pane
names a comment, a project opened from split content at a comment through the
Tasks redirect, and a discussion id that is not a message id; each fails
without the change. The chip click itself is checked in the browser, since
`openDocument` reads split and block context.

## Prior art

- #8675: made shared project links paste as mentions, and left discussion links as links because the mention could not open a comment.
- #8525: `openProject` retargets an open project instead of mounting a second pane; project mentions now use it.
- #13576: the project block handle lands a notification on its comment in a split already showing the project.
- #13599 and #13723: comment links and notifications open at the comment on a phone, through `openDocument` and the Discussion sheet.
- #10767: database links keep their table and view through `withDatabaseLinkParams`, the same `toReference`-with-params pattern.
