---
pr: 6724
title: "fix(agents): stop sidebar rows stretching to fill the conversations nav"
date: 2026-09-22
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/components/AgentsSidebar.tsx"
  - "apps/web/src/features/soup/SoupEntityContextMenu.tsx"
severity: user-facing
source: backfilled
---

# fix(agents): stop sidebar rows stretching to fill the conversations nav

[#6724](https://github.com/macro-inc/macro/pull/6724), merged 2026-09-22.

## Symptom

In the Agents sidebar, searching conversations left the few matching rows spread far apart with large empty gaps between them (≈180px per row instead of a normal ~32px row).

`SoupEntityContextMenu` wraps each row in a trigger sized `size-full` (`height: 100%`). The Agents sidebar renders rows inside a fixed-height `flex-1` nav, so that percentage resolved against the nav and the rows shared its height whenever the list was short. With a long list the rows shrink to their content, which is why it only showed up with a search (or very few conversations).

## Root cause

_not recorded_

## Fix

- `SoupEntityContextMenu`: split `size-full` into `h-full w-full`. Identical CSS for every existing caller (none pass a height class), but `tailwind-merge` can now resolve a caller's `h-auto`/`h-*` against it, which it could not do against `size-full`.
- `AgentsSidebar`: the row trigger passes `h-auto shrink-0` so rows stay content-sized and don't flex-grow.

## How it was found

_not recorded_

## Prevention

- Reproduced on the local Cloud stack with 6 conversations and a `hell` search, then confirmed the fix via Vite hot reload: rows stack tightly in both the filtered and unfiltered list, and the right-click entity menu still opens on rows.
- After merging `main`, `just check` passes.
- AgentsSidebar, soup, and view-shell vitest suites passed earlier (56 tests). Note: `bunx vitest` cannot start in this Cloud VM because `src/lib/core/vitest.config.ts` resolves `tsconfigPaths({ root: '../../../' })` to `/` when the repo sits at `/workspace`.

Before (left) / after (right):

[Agents sidebar search results before and after the fix](https://cursor.com/agents/bc-8756f1d5-0761-40f2-8e80-c9da1ce796a9/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fagents-search-spacing-before-after.png)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-8756f1d5-0761-40f2-8e80-c9da1ce796a9?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-8756f1d5-0761-40f2-8e80-c9da1ce796a9&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
