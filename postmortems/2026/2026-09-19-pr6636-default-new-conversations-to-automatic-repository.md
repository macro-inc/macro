---
pr: 6636
title: "fix(agents): default new conversations to Automatic repository"
date: 2026-09-19
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/core/repository.test.ts"
  - "apps/web/src/features/agents-view/core/repository.ts"
  - "apps/web/src/features/agents-view/primitives/recent-repositories.ts"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/agents-view/views/RepositoryPicker.test.tsx"
  - "apps/web/src/features/agents-view/views/RepositoryPicker.tsx"
  - "docs/AGENT_GUIDE/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): default new conversations to Automatic repository

[#6636](https://github.com/macro-inc/macro/pull/6636), merged 2026-09-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

New coding conversations always start on **Choose repository** (Automatic) instead of the last used / top repo.

The repository dropdown only offers repositories from `GET /agent-repositories` (the listing a session is allowed to use):

- Unlisted recents no longer appear
- Typed GitHub URLs that are not in the listing are no longer offered as **Use owner/repo**

Listed recents are still remembered and shown first in the dropdown; they just no longer change the Automatic default.

## How it was found

_not recorded_

## Prevention

- [x] Unit tests for `orderRepositories`, `RepositoryPicker`, and `NewChatPage` (33 passing)
- [x] `just check` on the changed files
- [ ] Browser: open Agents → New conversation → select a connected coding agent → confirm the trigger says **Choose repository** and the dropdown starts with **Choose automatically**, with no unlisted repos

Local Cursor was not connected in this environment, so the live drawer could not be opened. Coverage is the unit tests above.


<div><a href="https://cursor.com/agents/bc-4db3304a-33ad-4f28-baeb-02420ce4e45d?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-4db3304a-33ad-4f28-baeb-02420ce4e45d&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
