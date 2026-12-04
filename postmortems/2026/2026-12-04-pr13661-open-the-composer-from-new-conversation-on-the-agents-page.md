---
pr: 13661
title: "fix(agents): open the composer from New conversation on the Agents page"
date: 2026-12-04
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.test.tsx"
  - "postmortems/2026/2026-12-04-pr13661-open-the-composer-from-new-conversation-on-the-agents-page.md"
severity: user-facing
source: written
---

# fix(agents): open the composer from New conversation on the Agents page

[#13661](https://github.com/macro-inc/macro/pull/13661), merged 2026-12-04.

## Symptom

With the Agents page (the roster, with Add agent) or Connections open in the
Agents view, choosing New → Conversation did nothing: the page stayed, and no
composer opened. New → Work agent still worked.

## Root cause

`showComposer` in `AgentsView.tsx` left a management page with
`panel.handle.replace({ next: { type: 'component', id: 'agents' } })`. Those
pages are the same `agents` location with an `agentPage` param, and the split
router's `isUnchanged` (`lib/split-router/router/pane-navigation.ts`) drops a
navigation to the location already shown that hands over no new props. Since
#12562 the desktop switch to the composer depends on that replace landing
(before, it set the page locally), so it became a no-op.

## Fix

The replace now carries a fresh `agentPageRequest`, as `openPage`,
`openAgentsPage` and the universal input already do, so the router sees a new
visit and the workspace's entry effect sets the page back to the composer.
An Ask Macro or launcher request that lands on an open Agents page now shows
the composer in place on every layout, as phones already did, since its own
entry is already the composer's location and navigating again would push a
second entry for it.

## How it was found

A user report with a screen recording; the cause was found by comparing the
Conversation and Work agent paths in code and reading the router's
unchanged-navigation check.

## Prevention

`AgentsView.test.tsx` opens Conversation from the Agents page on desktop and
touch with a replace that, like the router, ignores a same-location navigation
without params.

## Prior art

- [#10671](https://github.com/macro-inc/macro/pull/10671): repeating Try it for
  the same agent did nothing; it introduced `agentPageRequest` because a
  navigation to `/agents` with the same params is not a new visit.
- [#12562](https://github.com/macro-inc/macro/pull/12562): moved Agents page
  switches to in-pane replace navigation, which introduced this regression.
- [#8896](https://github.com/macro-inc/macro/pull/8896): the Agents routes share
  one mount, so moving between them relies on the committed entry changing.
