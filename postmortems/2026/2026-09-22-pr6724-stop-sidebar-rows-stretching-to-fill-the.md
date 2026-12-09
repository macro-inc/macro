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
source: enriched
---

# fix(agents): stop sidebar rows stretching to fill the conversations nav

[#6724](https://github.com/macro-inc/macro/pull/6724), merged 2026-09-22.

## Symptom

Searching the Agents sidebar could stretch a handful of matching rows to fill its height.

## Root cause

`SoupEntityContextMenu` used `size-full`, which Tailwind's class merge did not resolve against the caller's `h-auto`.

## Fix

`SoupEntityContextMenu.tsx` uses separate height and width defaults. The override in `AgentsSidebar.tsx` keeps each trigger content-sized.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#6721](https://github.com/macro-inc/macro/pull/6721): added the caller-side height override.
