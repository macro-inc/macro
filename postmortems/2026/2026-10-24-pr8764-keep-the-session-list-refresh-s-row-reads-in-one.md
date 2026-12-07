---
pr: 8764
title: "fix(agents): keep the session list refresh's row reads in one trace"
date: 2026-10-24
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/agent-session/list-sync.test.ts"
  - "apps/web/src/lib/queries/agent-session/list-sync.ts"
severity: user-facing
source: enriched
---

# fix(agents): keep the session list refresh's row reads in one trace

[#8764](https://github.com/macro-inc/macro/pull/8764), merged 2026-10-24.

## Symptom

A session-list refresh and its row reads appeared in separate traces.

## Root cause

Ambient browser context was lost after the first await in `agent-session/list-sync.ts`. The row reads created spans without an explicit parent.

## Fix

Pass the refresh span into `readSessionRows` and start its phase spans as children. The refetch and row reads are now traceable as one refresh pass.

## How it was found

Development telemetry showed the refresh root and its row-read spans in different traces.

## Prevention

`queries/agent-session/list-sync.test.ts` checks that refetch and every row read are children of the refresh span.

## Prior art

- [#8755](https://github.com/macro-inc/macro/pull/8755): Added the row reads whose spans were detached.
