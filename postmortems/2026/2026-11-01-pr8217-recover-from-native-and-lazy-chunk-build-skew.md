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
source: backfilled
---

# fix(web): recover from native and lazy-chunk build skew

[#8217](https://github.com/macro-inc/macro/pull/8217), merged 2026-11-01.

## Symptom

_not recorded_

## Root cause

Artifacts from different client builds run together and break each other. This is separate from stale clients calling a newer server, which #8212 covers.

- **Lazy chunks vs deploy.** After a deploy prunes a build's files, opening a lazy route fails with `vite:preloadError` and the app drops to the root "Something went terribly wrong · Failed to fetch dynamically imported module" screen. Main only records a reload offer, which that screen hides. A hidden tab whose stale build keeps failing reloads itself in a loop: 60 reloads in 20 seconds in a browser harness on main.
- **Native shell vs over-the-air bundle.** A native app older than `graphql_cache_init_with_schema` shows a generic "Local cache unavailable" toast on every launch. One older than `graphql_cache_inspect_mutations` shows a "Macro update required" toast. Neither offers the update that fixes it.
- **Unchecked native dependencies.** Nothing checked which native commands the web bundle calls, so a bundle could start calling a command older apps lack without anyone noticing in review.

The cache engine vs bundle skew this branch first addressed is fixed on main by #8252, which names each build's coordinator SharedWorker by its build time; this branch adopts it.

## Fix

- **Recover from chunk failures** (`reloadForNewerBuild.ts`, `index.tsx`). `vite:preloadError` calls `recoverFromFailedLoad`. It reloads into the deployed build right away when that loses nothing: the device is online, no call or upload holds the tab, and no text is being typed. Otherwise it falls back to main's reload offer. Either automatic reload, the immediate one or the offer's reload of a hidden tab, happens at most once per build per tab session. `sessionStorage` records every build the tab reloaded for, so neither one stale build nor two served in turn can loop, and without storage it never reloads by itself.
- **Ask for a native update** (`tauri-host.ts`, `graphql-soup.ts`, `nativeUpdateRequired.ts`, `TauriProvider.tsx`). A missing `graphql_cache_init_with_schema` raises `NativeCacheUpgradeRequiredError` with a cache-specific message. It still never falls back to `graphql_cache_init`, whose compiled-in schema can lack fields the bundle reads; main already behaves that way. `NativeCacheUpgradeRequiredError` opens the existing update-required dialog once per launch with its reason, instead of a toast, and the bundle runs uncached. The dialog opens for the reason even after the user dismissed the bundle updater's request, and the reason replaces the desktop updater's status text. The cache notice says drafts saved on the device don't sync until the update. Other initialization failures keep main's toast.
- **Guard native skew** (`apps/web/native-commands.json`, `src/lib/tauri/native-commands.test.ts`). The list holds the 113 native commands the web bundle calls. The test parses the shipped sources with the TypeScript compiler. It reads string literals, conditionals, scoped `const` strings, parameters typed as literal unions, wrappers such as the cache host's `request`, and `addPluginListener`. It fails when a call is missing from the list, when the command isn't registered, or when it can't read the command name. Registered means listed in `generate_handler!`, in the array an in-repo plugin's `build.rs` passes to `tauri_plugin::Builder::new`, or provided by a published plugin the app installs through its `init` or `Builder`. A new native dependency is therefore a reviewed diff next to `min-native-build.json`.
- **Docs.** `apps/web/AGENTS.md` (native commands), `crates/client/README.md`, and the navigation and email agent guides. Nothing under `apps/web/tauri/` changes, so no store release is needed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/mobile/nativeUpdateRequired.test.ts`
- `apps/web/src/lib/core/util/reloadForNewerBuild.test.ts`
- `apps/web/src/lib/graphql-cache/host/tauri-host.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts`
- `apps/web/src/lib/tauri/native-commands.test.ts`

## Prior art

_not recorded_
