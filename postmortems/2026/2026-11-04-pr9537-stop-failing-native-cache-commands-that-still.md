---
pr: 9537
title: "fix(graphql-cache): stop failing native cache commands that still commit"
date: 2026-11-04
area: "graphql-cache"
crates:
  - "web"
paths:
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.ts"
severity: user-facing
source: enriched
---

# fix(graphql-cache): stop failing native cache commands that still commit

[#9537](https://github.com/macro-inc/macro/pull/9537), merged 2026-11-04.

## Symptom

Desktop GraphQL cache calls could report IPC timeouts even though their native writes subsequently committed.

## Root cause

`tauri-host.ts` applied a ten-second frontend timer to operations it could not cancel. An overdue timer could also win after a page stall even with the response already waiting.

## Fix

`TIMED_COMMANDS` restricts deadlines to reads and initialization, so mutating commands wait for the native result. Overdue timers rearm after a detected page stall and record that stall on the trace.

## How it was found

Production IPC traces showed clustered late deadlines followed by fast requests in the same sessions.

## Prevention

`apps/web/src/lib/graphql-cache/host/tauri-host.test.ts` covers mutating commands and deadlines across page stalls.

## Prior art

None found.
