---
pr: 6731
title: "fix(web): stop the sidebar active-call badge overlapping the Chat glyph"
date: 2026-09-23
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/sidebar-next/list-nav.tsx"
severity: user-facing
source: backfilled
---

# fix(web): stop the sidebar active-call badge overlapping the Chat glyph

[#6731](https://github.com/macro-inc/macro/pull/6731), merged 2026-09-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In the sidebar rail, the active-call phone badge on the Chat nav button was pinned flush to the button's top-right corner (`absolute top-0 right-0`, `size-3.5`). The nav glyph is `size-5.5` inside a `size-8` button, so it is inset ~5px from that corner — the 14px phone badge landed squarely on top of the chats-circle icon.

Moved the badge outside the button box and shrank it slightly (`-top-1 -right-1`, `size-3`) so the two glyphs read as separate marks. The rail's `px-2.5` padding absorbs the overhang, so nothing is clipped by the rail's `overflow-hidden`.

## How it was found

_not recorded_

## Prevention

Ran the local stack, logged in, and temporarily forced the active-call state on to render the badge, then compared before/after (the force was reverted before committing).

[Before and after: the phone badge no longer overlaps the chats-circle icon](https://cursor.com/agents/bc-ee9773d0-7188-4159-9288-a746bb42f895/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcall_badge_zoom_before_after.png)

[Sidebar rail with the repositioned active-call badge](https://cursor.com/agents/bc-ee9773d0-7188-4159-9288-a746bb42f895/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcall_badge_rail_after.png)

- `just check` — passes
- `apps/web` `bun run check` (tsc + biome) — passes
- `apps/web` `bun run lint` — passes
- `src/components/**` vitest suite — 28 files / 261 tests pass

Note: `bunx vitest run` cannot start in this container. `apps/web/src/lib/core/vitest.config.ts` passes `tsconfigPaths({ root: '../../../' })`, which vite-tsconfig-paths resolves against the project root (`apps/web`) and so crawls `/`; scanning `/proc/<pid>/net` throws `EINVAL` here. This reproduces on a clean checkout and is unrelated to this change. I ran the suite via a throwaway config with a correctly anchored `tsconfigPaths` root.


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-ee9773d0-7188-4159-9288-a746bb42f895?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-ee9773d0-7188-4159-9288-a746bb42f895&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
