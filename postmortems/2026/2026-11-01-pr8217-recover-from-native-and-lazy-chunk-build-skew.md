---
pr: 8217
title: "fix(web): recover from native and lazy-chunk build skew"
date: 2026-11-01
area: "web"
crates:
  - "client"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/native-commands.json"
  - "apps/web/src/index.tsx"
  - "apps/web/src/lib/core/mobile/nativeUpdateRequired.test.ts"
  - "apps/web/src/lib/core/mobile/nativeUpdateRequired.ts"
  - "apps/web/src/lib/core/util/reloadForNewerBuild.test.ts"
  - "apps/web/src/lib/core/util/reloadForNewerBuild.ts"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.test.ts"
  - "apps/web/src/lib/graphql-cache/host/tauri-host.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/tauri/TauriProvider.tsx"
  - "apps/web/src/lib/tauri/native-commands.test.ts"
  - "crates/client/README.md"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(web): recover from native and lazy-chunk build skew

[#8217](https://github.com/macro-inc/macro/pull/8217), merged 2026-11-01.

## Symptom

Deployments could break lazy route loads or trigger repeated reloads in hidden tabs. Older native shells could also show a generic cache failure when an over-the-air bundle used a newer command.

## Root cause

The preload handler only offered reload and did not reliably bound repeated attempts. The web bundle could invoke native commands absent from older shells without a checked inventory or a specific upgrade path.

## Fix

`reloadForNewerBuild.ts` attempts recovery once per build per tab when reload is safe. `tauri-host.ts` detects missing cache initialization support and `nativeUpdateRequired.ts` requests a native update while the bundle runs uncached.

## How it was found

A browser harness reproduced repeated reloads after swapping builds, and a native IPC shim reproduced the missing command.

## Prevention

`apps/web/src/lib/core/util/reloadForNewerBuild.test.ts` covers reload recovery. `apps/web/src/lib/tauri/native-commands.test.ts` validates command inventory against shipped calls and native registrations.

## Prior art

- [#8252](https://github.com/macro-inc/macro/pull/8252): Isolated cache coordinators by build to address another native bundle skew path.
