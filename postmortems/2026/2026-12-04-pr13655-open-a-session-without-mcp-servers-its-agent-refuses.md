---
pr: 13655
title: "fix(agent_session): open a session without MCP servers its agent refuses"
date: 2026-12-04
area: "agent_session"
crates:
  - "agent_session_core"
  - "agent_inmem_core"
paths:
  - "crates/ai/sessions/agent_inmem/core/src/agent.rs"
  - "crates/ai/sessions/agent_session/AGENTS.md"
  - "crates/ai/sessions/agent_session/core/src/connection/test.rs"
  - "crates/ai/sessions/agent_session/core/src/service/test.rs"
  - "crates/ai/sessions/agent_session/core/src/session/actors.rs"
  - "crates/ai/sessions/agent_session/core/src/session/session.rs"
  - "crates/ai/sessions/agent_session/core/src/session/tests.rs"
  - "crates/ai/sessions/agent_session/core/src/session/types.rs"
severity: user-facing
source: written
---

# fix(agent_session): open a session without MCP servers its agent refuses

[#13655](https://github.com/macro-inc/macro/pull/13655), merged YYYY-MM-DD.

## Symptom

Every session with an agent run through OpenClaw's ACP bridge on a customer's
own computer showed "Session disconnected" as it was created, and its first
prompt stayed queued.

## Root cause

The bridge refuses `session/new` with any MCP servers (`-32603`, "ACP bridge
mode does not support per-session MCP servers"), and advertises
`mcpCapabilities.http: false`. The session machine sent Macro's MCP servers
regardless and treated any error to the opening request as the session being
refused, so it stopped the session about 30 ms in.

## Fix

An opening request that carried MCP servers, refused by an agent that did not
offer HTTP MCP with an error saying MCP servers are not supported, is sent
once more without them. What the refused request carried decides, not the server list
at the time of the refusal. The session runs without Macro's servers until its
next opening, which offers them again. The tools of the servers the agent
took are listed for telemetry once an opening hands them over. Any other refusal still
stops the session.

## How it was found

Reports of agents on customers' computers that never answered, traced in
production to `session/new` refused with the bridge's error. Review of the
first version found the retry reading the current server list, matching any
error that mentioned MCP, and skipping the tool listing for good. A second
review found the check still matching a path such as `/work/mcp-support`, and
the listing using the servers the session started with. A third found the
check matching an MCP server's unsupported sign-in, and the listing using
servers replaced while a load was out, which an agent that cannot resume never
took. A fourth found the sign-in error worded so that "unsupported" came right
after "MCP server"; a clause now counts only when it ends refusing the
servers. A fifth found that rule missing a refusal that says by whom ("not
supported by this cloud adapter"); a qualifier opened by "by", "in", "on",
"for", "via" or "yet" may now follow the refusal.

## Prevention

`session/tests.rs` drives the machine with the bridge's exact error through
new, resume and load openings, a second refusal, a refusal with no servers to
drop, servers replaced while the request is out, refusals that do not name MCP
or only mention MCP servers or something unsupported, an agent that offers
HTTP MCP, a reload that offers the servers again, and which servers the session
has after an opening or refresh the agent took or refused. `service/test.rs`
checks on the actor that the tools of the servers a later opening hands over
are listed, after the user changed them before and while it was out. The
`crates/ai/sessions/agent_session/AGENTS.md` note records the retry.

## Prior art

- [#7871](https://github.com/macro-inc/macro/pull/7871): hands live sessions
  newly connected MCP servers via `session/resume`, the refresh this skips
  while servers are refused.
- [#6431](https://github.com/macro-inc/macro/pull/6431): added the Codex
  cloud adapter, which refuses MCP servers the same way (`-32602`) without
  advertising HTTP MCP.
- [#5903](https://github.com/macro-inc/macro/pull/5903): fails a stalled
  handshake fast; a refused opening fails the same way.
