---
pr: 14209
title: "fix(agents): open a fresh agent creator for a draft URL the tab doesn't know"
date: 2026-12-06
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agent-creator/AGENTS.md"
  - "apps/web/src/features/agent-creator/primitives/agent-drafts.ts"
  - "apps/web/src/features/agents-view/route-views.test.tsx"
  - "apps/web/src/features/agents-view/route-views.tsx"
  - "postmortems/2026/2026-12-06-pr14209-open-a-fresh-agent-creator-for-a-draft-url-the-tab-doesn-t-know.md"
severity: user-facing
source: written
---

# fix(agents): open a fresh agent creator for a draft URL the tab doesn't know

[#14209](https://github.com/macro-inc/macro/pull/14209), merged 2026-12-06.

## Symptom

Reloading `/app/agents/dm/agent-draft-<id>` showed the Agents page's "What should we work on?" composer: no agent creator and no redirect.

## Root cause

An agent being invited lives only in its tab's memory (#13366). A reload, or a restored layout, names a draft the tab doesn't know; the Agents view dropped that id (`knownDm`) and fell through to its default page, and nothing sent the URL anywhere useful.

## Fix

`AgentsRouteView` replaces a draft URL the tab doesn't know with a fresh draft's, in the same history entry, so the creator opens again. What was typed before the reload is still gone: drafts are never stored.

## How it was found

Dev QA re-testing #14195.

## Prevention

Route view tests cover an unknown draft (replaced by a fresh one) and a known draft (left alone). A URL for state that lives only in memory needs a deliberate answer for a reload, not the route's default page.

## Prior art

- [#13366](https://github.com/macro-inc/macro/pull/13366): made drafts tab-memory only; a reload ends them.
- [#9341](https://github.com/macro-inc/macro/pull/9341), [#11297](https://github.com/macro-inc/macro/pull/11297): pending DMs, the other memory-only conversation reachable by URL.
- [#13368](https://github.com/macro-inc/macro/pull/13368), [#14195](https://github.com/macro-inc/macro/pull/14195): Agents URLs that showed the generic composer for other reasons.
