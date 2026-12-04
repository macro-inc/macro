---
pr: 14021
title: "fix(agents): make Back work on an Agents page with nothing behind it"
date: 2026-12-04
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/archive-navigation.test.ts"
  - "apps/web/src/features/agents-view/primitives/open-page.ts"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
severity: user-facing
source: written
---

# fix(agents): make Back work on an Agents page with nothing behind it

[#14021](https://github.com/macro-inc/macro/pull/14021), merged YYYY-MM-DD.

## Symptom

In the iOS app, opening Agents from the dock could show the Agents page with a
Back button in its top bar that did nothing, however often it was tapped.

## Root cause

A native dock tap resets the pane stack to one entry and resumes the workspace
on its last page, so Back has no history to step through and falls back to
`replace({ type: 'component', id: 'agents' })`. The Agents and Integrations
pages, and the composer, share the conversation list's location (`/agents`);
what they show lives in entry props or local state. So that replace named the
location already shown and handed over no props, and the split router treats
such a navigation as unchanged and ignores it.

## Fix

`leaveAgentsPage` (`primitives/open-page.ts`) steps back when it can, and
otherwise replaces the entry with a fresh `agentPageRequest`, which makes the
conversation list a new visit, as `showComposer` already did.

## How it was found

Product analytics for the report showed repeated taps on the Agents top bar's
Back right after a dock tap, with the URL staying on `/agents`. A test on the
real split router showed the old fallback leaving the page's params in place.

## Prevention

`archive-navigation.test.ts` leaves a single-entry Agents page through
`leaveAgentsPage` on the real split router; it fails with the old fallback.

## Prior art

- [#7332](https://github.com/macro-inc/macro/pull/7332): Back controls must go through the shared back path; a path that bypasses it breaks silently.
- [#9213](https://github.com/macro-inc/macro/pull/9213): a view that is the only pane in the stack has nowhere for Back to go unless something is put behind it.
- [#13368](https://github.com/macro-inc/macro/pull/13368): the Agents workspace mounts while the split still reports the entry being left; Back there needs its own handling.
