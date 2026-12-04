---
pr: 7077
title: "fix(agents): collapse navigation into an overlay in narrow splits"
date: 2026-09-28
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
severity: user-facing
source: backfilled
---

# fix(agents): collapse navigation into an overlay in narrow splits

[#7077](https://github.com/macro-inc/macro/pull/7077), merged 2026-09-28.

## Symptom

In a narrow Agents split the composer became extremely narrow: the "What should we build?" heading wrapped and the prompt box was squeezed to roughly 280px while the Conversations sidebar stayed docked next to it.

`AgentsView` passed `breakpoints={{ collapsed: 0 }}` / `layoutBreakpoint="collapsed"` to `ViewShell.Root`, so the shell's layout breakpoint could never match. The sidebar therefore stayed docked at every width and, once the split fell below `aside.min + main.min`, the resize solver scaled both panels down proportionally.

## Root cause

_not recorded_

## Fix

Drop the override so the Agents workspace uses the shared 720px `narrow` breakpoint like Home, Email, Tasks, Channels, Drive, and Reviews. Below 720px the sidebar becomes a dismissible overlay (hamburger / `Cmd+.`), and Main gets the full width. Wide layouts and the sticky collapse preference are unchanged. This matches the behaviour already described for Agents in `docs/AGENT_GUIDE/navigation.md`.

## How it was found

_not recorded_

## Prevention

- `bun run test` for `NewChatPage.test.tsx` and `ViewShell.test.tsx` (61 passed), `just check` OK.
- Local stack, Agents workspace in a ~500px-wide shell:

Before (sidebar docked, composer squeezed):

[Narrow agents view before](https://cursor.com/agents/bc-a377bed1-77bc-4942-aed9-f670faaae445/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fagents-narrow-before.png)

After (sidebar collapsed, hamburger in the top bar, composer at full width):

[Narrow agents view after](https://cursor.com/agents/bc-a377bed1-77bc-4942-aed9-f670faaae445/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fagents-narrow-after.png)

Hamburger opens the navigation as an overlay; Escape / backdrop closes it:

[Narrow agents view with navigation overlay](https://cursor.com/agents/bc-a377bed1-77bc-4942-aed9-f670faaae445/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fagents-narrow-overlay.png)

At 1400px the sidebar docks beside Main as before.

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-a377bed1-77bc-4942-aed9-f670faaae445?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-a377bed1-77bc-4942-aed9-f670faaae445&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
