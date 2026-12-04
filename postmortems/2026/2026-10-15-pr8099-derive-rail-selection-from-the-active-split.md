---
pr: 8099
title: "fix(navigation): derive rail selection from the active split"
date: 2026-10-15
area: "navigation"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/sidebar-next/list-nav.test.tsx"
  - "apps/web/src/components/app/sidebar-next/list-nav.tsx"
  - "apps/web/src/lib/split-router/router/create-router.ts"
  - "apps/web/src/lib/split-router/router/pane-list.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(navigation): derive rail selection from the active split

[#8099](https://github.com/macro-inc/macro/pull/8099), merged 2026-10-15.

## Symptom

A rapid press of Agents and then Home could still navigate to Agents and leave the rail selection out of sync.

## Root cause

The rail combined active split, URL, and optimistic state. Its delayed handler dropped a Home press while an Agents route preload was pending and Home remained visible.

## Fix

Derive selection from router-backed split content in `apps/web/src/components/app/sidebar-next/list-nav.tsx`. Cancel superseded navigation and pending panes through the router while preserving the current entry.

## How it was found

_not recorded_

## Prevention

Test deferred routes, rapid presses, and entry preservation in `apps/web/src/components/app/sidebar-next/list-nav.test.tsx`.

## Prior art

None found.
