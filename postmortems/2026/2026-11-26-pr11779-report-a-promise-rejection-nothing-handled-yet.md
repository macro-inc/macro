---
pr: 11779
title: "fix(code-execution): report a promise rejection nothing handled yet"
date: 2026-11-26
area: "code-execution"
crates:
  - "code_execution"
paths:
  - "crates/code_execution/AGENTS.md"
  - "crates/code_execution/src/outbound/deno/bootstrap.mjs"
  - "crates/code_execution/src/outbound/deno/test.rs"
severity: user-facing
source: backfilled
---

# fix(code-execution): report a promise rejection nothing handled yet

[#11779](https://github.com/macro-inc/macro/pull/11779), merged 2026-11-26.

## Symptom

_not recorded_

## Root cause

A code-mode program that starts a call early and awaits it after other work dies when that call fails first. Deno treats the rejection as unhandled and exits with no frame, so the run reads only "Deno exited without a result", and the model has to rewrite the program blind.

In one production run, a program started `web.fetch` and two `web.search` calls with `Promise.all`, then walked an email search, and awaited the `Promise.all` last. The fetch answered 422, and the Deno child exited with code 1 eight milliseconds later (`process.exit_code = 1`, not killed). Over the last week, seven runs ended this way.

## Fix

- The bootstrap listens for `unhandledrejection`. It emits the rejection's reason as the run's error, then warns, as the call-limit stop does, that calls already started (writes included) may have taken effect, and says how to avoid it: await or catch each promise where it starts, or use `Promise.allSettled`. The run still stops at that point, as before, but now it says why.
- A reason that can't become a string (a null-prototype object, a throwing `toString`) falls back to `Deno.inspect` instead of making the listener throw.
- New real-Deno test `reports_a_rejection_nothing_handled_yet`. It rejects a promise while a request to a server that never answers is pending. Before the fix it fails with `Deno exited without a result`; after the fix it gets the 422 message, the warning and the advice.
- New real-Deno test `reports_a_rejection_whose_reason_cannot_become_a_string`: a null-prototype reason reports as `[Object: null prototype] { status: "page unreadable" }`.
- `crates/code_execution/AGENTS.md` notes the listener.

`the_cpu_limit_stops_a_busy_program` fails on this machine with "Deno runner infrastructure failed", with and without this change. It is a host limit and unrelated to this PR.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
