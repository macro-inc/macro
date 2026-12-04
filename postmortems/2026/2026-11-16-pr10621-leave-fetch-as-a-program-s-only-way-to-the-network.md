---
pr: 10621
title: "fix(code-execution): leave fetch as a program's only way to the network"
date: 2026-11-16
area: "code-execution"
crates:
  - "code_execution"
paths:
  - "crates/code_execution/AGENTS.md"
  - "crates/code_execution/README.md"
  - "crates/code_execution/src/outbound/deno.rs"
  - "crates/code_execution/src/outbound/deno/bootstrap.mjs"
  - "crates/code_execution/src/outbound/deno/test.rs"
  - "crates/code_execution/src/outbound/deno/unavailable.mjs"
severity: user-facing
source: backfilled
---

# fix(code-execution): leave fetch as a program's only way to the network

[#10621](https://github.com/macro-inc/macro/pull/10621), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

APIs tell a program's request from the person's by the `x-macro-code-execution` header, which the bootstrap's `fetch` adds. That holds only if `fetch` is the program's only way to the network. A program could also open a raw socket, start a worker, or load a Node built-in (`node:net`, `node:http`, `node:_tls_wrap`, `getBuiltinModule` from `node:process`, `process.binding`). Each of those could send the run's token without the header, in attended and unattended runs alike, and in a dry run it could also send writes.

## Fix

- In every run, the bootstrap removes `Deno.connect`, `connectTls`, `startTls`, `listen`, `listenTls`, `serve`, `serveHttp` and `upgradeWebSocket`, as well as WebSocket, WebSocketStream, EventSource, `Deno[Deno.internal]`, and `process.getBuiltinModule`, `binding` and `_linkedBinding`. Unattended programs also lose `Worker`; attended ones already throw on it.
- The import map is now an allowlist. It's built from one list of every Node built-in the pinned Deno resolves. Each one maps to `unavailable.mjs`, which throws a clear error, except a short list (`NODE_ALLOWED`: buffer, crypto, events, path, stream, url, util, zlib and the like) that never connects, starts a process or loads another built-in. Timer modules still go to `timers.mjs`.
- Tests:
  - Attended and unattended programs try to send a request with the token every known way (`Deno.connect`, WebSocket, Worker, `node:net`, bare `net`, `node:http`, `node:_http_client`, `node:_tls_wrap`, `node:child_process`, `createRequire`, `getBuiltinModule` from both `node:process` and `process`, `process.binding`, Deno internals) to a real 127.0.0.1 listener. The listener asserts that the only request to arrive is the final marked `fetch`.
  - Another test reads `builtinModules` from the pinned Deno and fails if the map is missing a listed built-in. It also checks that only `NODE_ALLOWED` loads in a program.
  - The existing SDK test still asserts that `fetch` carries the header.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
