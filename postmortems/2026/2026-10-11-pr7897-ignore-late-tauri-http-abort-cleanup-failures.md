---
pr: 7897
title: "fix(web): ignore late Tauri HTTP abort cleanup failures"
date: 2026-10-11
area: "web"
crates:
  - "web"
paths:
  - "apps/web/patches/%40tauri-apps%2Fplugin-http%402.5.9.patch"
  - "apps/web/src/lib/tauri/http-plugin.test.ts"
  - "bun.lock"
  - "nix-support/node_modules-hashes.json"
  - "package.json"
severity: user-facing
source: backfilled
---

# fix(web): ignore late Tauri HTTP abort cleanup failures

[#7897](https://github.com/macro-inc/macro/pull/7897), merged 2026-10-11.

## Symptom

_not recorded_

## Root cause

On Tauri, `platformFetch` (and `window.fetch`, which `index.tsx` proxies to it) uses `@tauri-apps/plugin-http` 2.5.9. Its `fetch`:

1. Adds `abort` listeners to the caller's `signal` (one for the request, one in the body stream's `start`). It never removes them, and it discards the IPC promises with `void`.
2. Has a `dropBody()` that calls `fetch_cancel_body`, which on the Rust side is `resources_table.close(rid)?`.

The Rust `fetch_read_body` already closes the body resource at end of stream (`plugins/http/src/commands.rs` in our pinned fork `06474e4`). When a signal aborts after the response was read, the leftover listener calls `dropBody()` on that closed id, and the rejected promise surfaces as an unhandled rejection. The same happens when a cancelled body is later aborted, because the id is closed twice. Our signals routinely abort late: `createSoupRequestSignal` combines `AbortSignal.timeout(12_000)` with the query signal and the shared offline controller (`getNativeNetworkAbortSignal`) through `AbortSignal.any`.

Upstream fixed exactly this in `@tauri-apps/plugin-http` **2.6.1**, with a JS-only change: `.catch(() => {})` on the cancel IPC calls and a `bodyDropped` guard so the body is dropped once.

## Fix

This PR backports the 2.6.1 JS change as a bun patch, `apps/web/patches/@user@example.com`, registered in the root `patchedDependencies`. The patch is the literal upstream diff of `dist-js/index.js` and `dist-js/index.cjs` between 2.5.9 and 2.6.1, which differ only in these hunks. I patched instead of bumping because the Rust plugin is pinned to our 2.5.9 fork (`apps/web/tauri/src-tauri/Cargo.toml`). The patch can be dropped once the JS and Rust plugins move to ≥ 2.6.1 together.

`nix-support/node_modules-hashes.json` is updated for both systems. The aarch64-darwin hash comes from running `tooling/scripts/update-node-modules-hash.sh` locally. The x86_64-linux hash comes from the `check node_modules nix` CI output, because no Linux builder is available locally.

## How it was found

_not recorded_

## Prevention

- New `apps/web/src/lib/tauri/http-plugin.test.ts` runs the real plugin `fetch` against a fake of the IPC bridge (`window.__TAURI_INTERNALS__.invoke`). The fake mirrors the Rust resource table: the body id closes at end of stream, and closing it again rejects with `The resource id N is invalid.`. The test aborts the signal after reading the body, and also after cancelling the body, then asserts no unhandled rejection.
  - Against unpatched 2.5.9, both cases fail with `expected [ 'The resource id 2 is invalid.' ] to deeply equal []`, the production message.
  - With the patch, both pass.
- A fresh `bun install` after deleting `node_modules/@tauri-apps/plugin-http` applies the patch to both `index.js` and `index.cjs`.
- `bunx vitest run --project tauri` passes (5 files, 15 tests). `bun run type-check` in `apps/web` and `just check` pass.
- I couldn't exercise this on an iOS device or simulator.


<div><a href="https://cursor.com/agents/bc-66a9caef-86ae-5dc5-b7ed-7b0b45e4ef0f?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-66a9caef-86ae-5dc5-b7ed-7b0b45e4ef0f&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
