---
pr: 7029
title: "fix(agents): keep the last agent while its availability loads"
date: 2026-09-25
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/queries/agent-roster-source.ts"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.test.tsx"
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/home/home-agent-composer.test.tsx"
  - "apps/web/src/features/home/home-agent-composer.tsx"
severity: user-facing
source: enriched
---

# fix(agents): keep the last agent while its availability loads

[#7029](https://github.com/macro-inc/macro/pull/7029), merged 2026-09-25.

## Symptom

Home could first show the compact composer and then jump to an expanded coding composer as the previous agent became available.

## Root cause

`NewChatPage` treated the roster's pending runtime data and placeholder connection status as confirmed unavailability.

## Fix

Expose `availabilityLoading` from the roster source and pass it from Home and Agents. Keep the saved agent selection while availability loads and skip it only if confirmed unavailable.

## How it was found

A browser trace showed the initial compact composer switching to the expanded one after connection status loaded.

## Prevention

Added recent-agent loading coverage in `NewChatPage.test.tsx` and updated `home-agent-composer.test.tsx`.

## Prior art

None found.
