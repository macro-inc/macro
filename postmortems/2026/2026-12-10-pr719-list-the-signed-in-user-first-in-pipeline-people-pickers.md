---
pr: 719
title: "fix(crm): list the signed-in user first in pipeline people pickers"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/block-database/database-mentions.tsx"
  - "apps/web/src/features/crm/add-to-pipeline-adapter.tsx"
  - "apps/web/src/features/crm/core/pipeline-record.test.ts"
  - "apps/web/src/features/crm/core/pipeline.ts"
  - "apps/web/src/features/crm/pipeline-adapter.tsx"
  - "apps/web/src/features/crm/pipeline-entries-adapter.tsx"
  - "apps/web/src/features/crm/pipeline-mention-picker.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/hooks/useUsersMention.ts"
  - "apps/web/tests/functional/pipeline-assignee-picker.spec.ts"
  - "apps/web/tests/functional/pipeline-assignee-picker/fixture.tsx"
  - "apps/web/tests/functional/pipeline-assignee-picker/index.html"
  - "apps/web/tests/functional/vite.config.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr719-list-the-signed-in-user-first-in-pipeline-people-pickers.md"
severity: user-facing
source: written
---

# fix(crm): list the signed-in user first in pipeline people pickers

[#719](https://github.com/macro-inc/macro-internal/pull/719).

## Symptom

Opening a pipeline Owner or other People cell did not list the signed-in
user until they typed their own name, so assigning a deal to yourself took a
search.

## Root cause

Pipeline People cells pick with the @-mention people menu
(`DatabaseMentionPicker` → `MentionsMenu` → `useUsersMention`). In that
menu's people mode the on-device directory ranks the viewer like anyone else;
only the Property mode that task Assignees use pins them while browsing. A
viewer with many contacts falls outside the first window, and
`peopleBeforeAgents` can only lift a viewer who is already listed.

## Fix

The pipeline's People cells add the signed-in user to the menu's options
through its `transformUsers` hook, as `scopedUserOptions` does for task
Assignees, and `peopleBeforeAgents` then lists them first. Other database and
mention menus keep their behavior. The menu used to judge that the directory
had answered from any listed person, so the added viewer would have hidden a
failed or timed out read; it now judges from the directory's own rows.

## How it was found

A user report from the CRM rollout.

## Prevention

`pipeline-assignee-picker.spec.ts` opens the picker on desktop and phone
with a directory window that leaves the viewer out, checks they are first,
and picks them with the arrow keys and Enter; it fails on the previous picker.
A `useUsersMention` test checks that a failed read is still read again and
offers Retry when a caller adds a person.

## Prior art

- #11095 (`2026-11-17-pr11095-list-you-people-then-agents-in-assignee-and-menus.md`):
  viewer first, then people, then agents, in assignee and @ menus.
- #12340 (`2026-11-29-pr12340-let-accounts-without-a-team-assign-themselves.md`):
  the Assignees picker adds the viewer when its roster leaves them out; the
  same pattern applied here at the picker.
- #11046 (`2026-11-17-pr11046-rank-matching-names-before-recent-people.md`):
  typed searches rank by name tiers, so the viewer is added only to the
  options, not pinned while typing.
