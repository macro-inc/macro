---
pr: 13666
title: "fix(agents): show an Ask Macro composer over the Agents page without a second entry"
date: 2026-12-04
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "postmortems/2026/2026-12-04-pr13666-show-an-ask-macro-composer-over-the-agents-page-without-a-second-entry.md"
severity: user-facing
source: written
---

# fix(agents): show an Ask Macro composer over the Agents page without a second entry

[#13666](https://github.com/macro-inc/macro/pull/13666), merged 2026-12-04.

## Symptom

Since #13661, an Ask Macro or launcher composer opened while the Agents page
(roster or Connections) was showing could push a second composer entry, so the
first Back from it appeared to do nothing.

## Root cause

On desktop, the focus-composer effect in `AgentsView.tsx` handed the request
to `showComposer` whenever the layout was not the phone list. The effect is
created before the workspace's entry effect, so it can still see the earlier
page (`agents`). `showComposer` then replaces the split with the Agents
location. The router used to drop that as unchanged, but since #13661 the
replace carries a fresh `agentPageRequest`, so it pushes a new entry on top of
the launcher's.

## Fix

The effect now shows the composer in place whenever its entry is the Agents
location, on every layout, as phones already did. Only requests that arrive on
another route (Routines, Archived) still navigate.

## How it was found

Code review of #13661.

## Prevention

None automated. The mocked `AgentsView.test.tsx` harness runs the entry effect
first, so a unit test there passes with either branch. A backend-free browser
test of Ask Macro over the roster would cover it.

## Prior art

- [#13661](https://github.com/macro-inc/macro/pull/13661): made the
  composer replace land from the Agents page, which exposed this path.
- [#10671](https://github.com/macro-inc/macro/pull/10671): introduced
  `agentPageRequest`, because a navigation to `/agents` with the same params is
  not a new visit.
