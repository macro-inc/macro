---
pr: 7283
title: "fix(email): list only personal tags in the email view sidebar"
date: 2026-10-06
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailSidebar.tsx"
  - "apps/web/src/features/property/tags/SidebarTagsSection.test.tsx"
  - "apps/web/src/features/property/tags/SidebarTagsSection.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(email): list only personal tags in the email view sidebar

[#7283](https://github.com/macro-inc/macro/pull/7283), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Team-shared tags don't make sense in the email view, so the email view's own left sidebar **Tags** section now lists only the user's personal tags.

- `SidebarTagsSection` gains an optional `scopes` prop. It filters the tag tree (scopes never share branches, so nested team folders drop out whole) and limits the `New tag` dialog: new tags start in the first listed scope, and Team sharing is offered only when `team` is included.
- `EmailSidebar` passes `['user']`. Tasks and Drive sidebars are unchanged and still list team tags.
- Agent guide note in the Email section.

An earlier commit on this branch scoped the thread side panel's tag picker instead; that was the wrong surface and is reverted here.

## How it was found

_not recorded_

## Prevention

- `vitest`: new `SidebarTagsSection` cases (personal-only scope hides flat and nested team tags; default still lists team tags). Sidebar and `email-view` suites pass.
- `tsc` for `apps/web` and `just check` pass.
- Browser check on the Cursor Cloud stack with the `team-perms` seed (Alice, team Acme): the email sidebar lists `docs`, `Follow up`, `Urgent` but not the team tag `Acme shared`; its `New tag` dialog keeps Personal selected and ignores Team; the Tasks sidebar still lists `Acme shared`.

[Email view sidebar lists personal tags only](https://cursor.com/agents/bc-bb84ffa7-7516-4b39-999d-b6563575d136/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Femail_view_sidebar_personal_tags_only.webp)

[Tasks view sidebar still lists the team tag](https://cursor.com/agents/bc-bb84ffa7-7516-4b39-999d-b6563575d136/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Ftasks_view_sidebar_still_shows_team_tag.webp)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-bb84ffa7-7516-4b39-999d-b6563575d136?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-bb84ffa7-7516-4b39-999d-b6563575d136&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
