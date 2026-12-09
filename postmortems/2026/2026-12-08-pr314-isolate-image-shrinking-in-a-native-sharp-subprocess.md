---
pr: 314
title: "fix(teammate): isolate image shrinking in a native sharp subprocess"
date: 2026-12-08
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/chat/DESIGN.md"
  - "packages/teammate/behavior/capabilities/chat/context.ts"
  - "packages/teammate/behavior/capabilities/chat/image-worker.mjs"
  - "packages/teammate/behavior/capabilities/chat/image.ts"
  - "packages/teammate/behavior/capabilities/chat/test/attachment.test.ts"
  - "packages/teammate/behavior/context/children.ts"
  - "packages/teammate/behavior/context/test/children.test.ts"
  - "packages/teammate/index.ts"
severity: user-facing
source: written
---

# fix(teammate): isolate image shrinking in a native sharp subprocess

[#314](https://github.com/macro-inc/macro-internal/pull/314).

## Symptom

Even with #14588 deployed, `viewAttachment` on a chat image still hung for the full 605 s capability-script kill window (`600 s` `scriptTimeoutMs` + `5 s` SIGTERM-to-SIGKILL grace) with zero child spans exported, stalling the reply turn.

## Root cause

Two issues combined:

- Capability scripts strip `LD_LIBRARY_PATH` in `childEnvironment` so Nix Chromium and `ffmpeg` do not break. Without `LD_LIBRARY_PATH`, Bun cannot `dlopen` `libstdc++.so.6` for `@img/sharp-linux-x64` / `libvips-cpp.so`, so `sharp` silently fell back to `@img/sharp-wasm32`. Under Bun, `@img/sharp-wasm32`'s Emscripten pthreads deadlock synchronously in `Atomics.wait` on the main JS thread.
- PR #14588 wrapped `sharpShrink` in an in-process `setTimeout(30_000)`. When `Atomics.wait` froze the JS main thread, neither `setTimeout` nor `SIGTERM` handlers could fire, so the script hung until the parent's `SIGKILL` and dropped all buffered spans.

## Fix

- Forward `LD_LIBRARY_PATH` from the agent process to capability scripts and the tool host via `MUPPET_NATIVE_LIBRARY_PATH` (`children.ts`, `index.ts`), keeping `LD_LIBRARY_PATH` unset for Chromium and Nix `ffmpeg`.
- Move image fitting into a dedicated detached child subprocess (`image-worker.mjs`, `image.ts`) that scopes `LD_LIBRARY_PATH` to itself so native `@img/sharp-linux-x64` loads, refuses `@img/sharp-wasm32` under Bun (exit code 86, retrying once under `node` when no library path is present, using plain ESM `.mjs` so Node 24 runs it even inside `node_modules/`), forwards outer `SIGTERM`/exit cleanup to the detached process group, and `SIGKILL`s the process group from the parent at 30 s (`ImageFitTimeoutError`).

## How it was found

Live production traces still showed 605 s `viewAttachment` capability-script kills with zero exported child spans after #14588 shipped. Running `sharp` under Bun with `LD_LIBRARY_PATH` unset reproduced the `Atomics.wait` deadlock on a 1200x3000 PNG immediately while native `libvips` finished in ~42 ms.

## Prevention

- `packages/teammate/behavior/capabilities/chat/test/attachment.test.ts` tests tall PNGs (with and without alpha), EXIF orientation rotation, forwarded `MUPPET_NATIVE_LIBRARY_PATH` with `LD_LIBRARY_PATH` unset, undecodable bytes, and a wedged `Atomics.wait` + `SIGTERM`-ignoring child killed by parent `SIGKILL` at the deadline.
- `packages/teammate/behavior/context/test/children.test.ts` pins `MUPPET_NATIVE_LIBRARY_PATH` forwarding without leaking `LD_LIBRARY_PATH`.

## Prior art

- [#14588](https://github.com/macro-inc/macro/pull/14588) `postmortems/2026/2026-12-07-pr14588-a-stalled-reply-never-shows-the-owner-runtime-wording-or-hangs-on-an-image.md`: Added an in-process `setTimeout(30_000)` wrapper around `sharpShrink`, which cannot interrupt a synchronous main-thread `Atomics.wait` block in `@img/sharp-wasm32`.
- [#14587](https://github.com/macro-inc/macro/pull/14587) `postmortems/2026/2026-12-07-pr14587-try-every-way-to-read-an-attachment-and-say-what-was-tried.md`: Showed that unenclosed waits in `viewAttachment` stall for the full 600 s script timeout with zero exported spans and must return `not_viewable` before the outer kill.
- [#13370](https://github.com/macro-inc/macro/pull/13370) `postmortems/2026/2026-12-03-pr13370-make-a-teammate-s-browser-steps-traceable-end-to.md`: Timed commands under `bwrap` must kill the whole process group, and killed script processes drop buffered spans unless they finish cleanly.
