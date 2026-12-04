---
pr: 11420
title: "fix(command): list recent agent sessions in the Cmd+K Agents tab"
date: 2026-11-19
area: "command"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/queries/entity-search.ts"
  - "apps/web/src/features/command/useCommandItems.test.ts"
severity: user-facing
source: enriched
---

# fix(command): list recent agent sessions in the Cmd+K Agents tab

[#11420](https://github.com/macro-inc/macro/pull/11420), merged 2026-11-19.

## Symptom

The Command-K Agents tab showed legacy chats but omitted recent agent sessions.

## Root cause

The `chats` category mapping only included the `chat` Quick Access bucket, while sessions were indexed under `agent_session`.

## Fix

Add `agent_session` to the category mapping in `features/command/queries/entity-search.ts`. The tab can now show sessions alongside legacy chats.

## How it was found

Code reading traced the Agents tab to the narrower Quick Access bucket mapping.

## Prevention

`apps/web/src/features/command/useCommandItems.test.ts` adds a recent-session test for the Agents category.

## Prior art

None found.
