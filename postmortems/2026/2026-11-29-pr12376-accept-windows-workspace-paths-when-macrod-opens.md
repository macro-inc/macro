---
pr: 12376
title: "fix(agents): accept Windows workspace paths when macrod opens a session"
date: 2026-11-29
area: "agents"
crates:
  - "agent_session"
paths:
  - "Cargo.lock"
  - "crates/agent_session/Cargo.toml"
  - "crates/agent_session/src/inbound/axum_router.rs"
  - "crates/agent_session/src/inbound/axum_router/test.rs"
  - "crates/agent_session/src/inbound/axum_router/test/workspace.rs"
severity: user-facing
source: backfilled
---

# fix(agents): accept Windows workspace paths when macrod opens a session

[#12376](https://github.com/macro-inc/macro/pull/12376), merged 2026-11-29.

## Symptom

_not recorded_

## Root cause

A local agent (macrod) running on Windows could never open a session. The
session create endpoint refused every workspace that did not start with `/`,
so the `C:\...` folder a Windows macrod sends was answered
`422 workspace must be an absolute path`. macrod logs that refusal only on its
own machine. The person who asked the agent for something waited 180 s until
the composer gave up with "this agent's machine did not open the session; make
sure macrod is running and up to date", and mentions and DMs to such an agent
got no reply at all.

## Fix

The workspace is a path on the runtime's machine, not on this host, so
`validate_workspace` now judges it by the rules of either kind of machine a
runtime runs on instead of only by a leading `/`:

```
workspace                             main                     this change
/home/x/code, /                       ok                       ok
C:\Users\x\code, C:/Users/x           422 not absolute         ok
\\server\share\code                   422 not absolute         ok
\\?\C:\Users\x\code                   422 not absolute         ok
C:\, \\server\share\, \\?\C:\         422 not absolute         ok (a root keeps its separator)
code\x, C:code, \Users\x              422 not absolute         422 not absolute
/home/x/code/                         422 trailing separator   422 trailing separator
C:\Users\x\code\, \\server\share\x\   422 not absolute         422 trailing separator
```

After the create the service treats the path as an opaque string. Every
reader was checked: it is stored as `TEXT` (no query compares or filters on
it), returned as-is in the API response and the SDK's `AgentSession`, and
sent back only to the runtime that supplied it, as the ACP `cwd` of
`session/new`, `session/load` and `session/resume`. Managed sandboxes never
read it (they always run in their image's path, and a managed bot's create
cannot carry a workspace), and external sessions are never routed to a
sandbox, Cursor or Codex.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
