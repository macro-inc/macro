---
pr: 14195
title: "fix(agents): open an agent DM or the agent creator from the Agents page"
date: 2026-12-05
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/mobile/model-selector.tsx"
  - "apps/web/src/features/agents-view/views/model-selector/desktop-model-selector.test.tsx"
  - "apps/web/src/features/agents-view/views/model-selector/desktop-model-selector.tsx"
  - "postmortems/2026/2026-12-05-pr14195-open-an-agent-dm-or-the-agent-creator-from-the-agents-page.md"
severity: user-facing
source: written
---

# fix(agents): open an agent DM or the agent creator from the Agents page

[#14195](https://github.com/macro-inc/macro/pull/14195), merged 2026-12-05.

## Symptom

On the Agents page, clicking an agent teammate's row or Invite agent changed the URL to `/app/agents/dm/<id>` but the main pane kept showing the new-conversation composer ("What should we work on?") for good. Loading the same URL directly showed the DM or the agent creator. The console showed an unhandled `TypeError: Cannot read properties of null (reading '0')` from Solid.

## Root cause

The model selector's `onCleanup` read `state.onFocusScopeChange`. `state` is `mergeProps(() => props.state, …)`, and `props.state` is the composer's object literal built from its memos, so the read re-ran a stale composer memo while the composer was being disposed. Solid's `cleanNode` found that memo's `owned` already cleared and threw, the disposal stopped, and the DM pane (already created) was never inserted. A direct load never unmounted a composer, so it never hit the cleanup.

## Fix

The desktop and phone selectors keep the focus-scope callback they call on opening and release the scope with that same callback on unmount. Their cleanups read nothing from `state`.

## How it was found

Dev QA in a headless browser. Logging injected into the served bundle showed the DM pane created but never connected; a local dev server's unhandled rejection stack pointed at the selector's cleanup, and removing that read made the creator render.

## Prevention

`desktop-model-selector.test.tsx` records reads of the selector's state during unmount and fails on the old cleanup. FE-77 already bans reading memos, props or accessors in a cleanup; reads through `mergeProps` over a function source count.

## Prior art

- [#13225](https://github.com/macro-inc/macro/pull/13225): a teardown callback read reactive state during disposal and re-entered it; the source of FE-77.
- [#9835](https://github.com/macro-inc/macro/pull/9835): a ref-clearing teardown read a stale memo, threw in cleanup and left search closed; snapshot at setup instead.
- [#13507](https://github.com/macro-inc/macro/pull/13507): a listener's return value ran as a cleanup during teardown and touched reactive state.
