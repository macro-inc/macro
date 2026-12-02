# mcp: tools through the teammate's Macro connections

The owner connects apps and MCP servers for the teammate in its Connections settings; the agent
harness holds the connections and their tokens and calls them as the teammate. This area is the
teammate's side: `servers`, `tools`, `search` and `call` over the harness's
`/teammates/me/connected-apps` routes, and `addServer`, `removeServer` and `testServer` for the
agent's own remote servers.

```
script ─ mcp.call ─ guards, caps (early) ─ relay: gate.ts (guards, caps, counted) ─ /agent-harness/… ─ harness ─ the app
```

| File         | What it holds                                                                            |
| ------------ | ---------------------------------------------------------------------------------------- |
| `config.ts`  | Routes, caps (200 a wake, 2000 a day; `mcpCallsPerWake`/`PerDay` in `agent.json`), limits. |
| `harness.ts` | The HTTP port: one `send`, the answers' schemas, and statuses mapped to failure values.  |
| `guarded.ts` | What a server and a call are to the guards and caps: kinds, keys, the tool name, `admit`. |
| `gate.ts`    | The relay's gate, in the agent's process: where the guards and caps hold.                |
| `ledger.ts`  | Calls per owner's day, by wake: files a script reads, held in memory by the agent.       |
| `result.ts`  | A result cut to 256 KB (content first, then structured content). Pure.                   |
| `index.ts`   | The functions, their spans, and the module.                                              |
| `context.ts` | The real ports: the SDK client's `agent-harness` address and key, the wake id, the disk. |
| `own.ts`     | The agent's own remote servers (`config/mcp.json`): the schema, names it can't take, the auth header from a vault item. Pure. |
| `host.ts`    | The sessions of the agent's own servers, by wake, behind the relay's `/local/mcp-own/`: started on first use, stopped when the wake ends. |

The agent may also add remote MCP servers of its own (streamable HTTP,
`https` only) with `addServer`: kind `own`, listed in its repository's
`config/mcp.json`, hosted by its process (`host.ts`, at the relay's local
route `/local/mcp-own/`) and gated the same way as connected apps. The file is read on every request, so a server added in a wake is
usable in that wake, on any brain. A key a server needs is a vault item the
file names; the agent's process discloses it (purpose `request_header`) into
the request's header when it connects (`context/remote.ts`), for the wake
that asked, and only from an item whose host is the server's host or a parent
of it (never an IP address), so it never reaches a script, the file, a log or
a span. Own servers are served only in a running wake (409 outside one). When
`config/mcp.json` can't be read, `servers` and `search` still list the
owner's apps and say why in `ownUnavailable`. Local stdio servers stay the
image's allowlist.

`context/index.ts` builds the gate with the agent's relay, and names a server for it from the
harness's listing (span `agent.mcp.server_name`).

- **No tool per app.** Claude Code's tool list stays fixed; a connected app's tools are data the
  agent finds with `search`/`tools` and calls through one function. A new connection needs no
  restart and no change to the prompt.
- **No key here.** In a script's process the SDK client points at the relay with its capability, so
  the address and key `context.ts` reads are the relay's; the relay adds the agent's key.
- **Refusals are values.** 404 `not_found`, 429 `rate_limited` (it didn't run), 400/401/403
  `refused`, 5xx, unreachable (with this process's own error), no address or key, timeout or an
  unreadable answer `upstream_failed` (a call's outcome is then unknown). A tool's own `isError` stays an `ok` answer: the text is the tool's, and for an app
  the owner hasn't connected it says how to connect it, which the agent passes on.
- **The relay holds the line.** A script can call the relay without the capability, so the guards
  and caps are enforced in the agent's process, by the relay's gate (`gate.ts`), on every
  `POST agent-harness/teammates/me/connected-apps/<kind>/<key>/calls`; any other method or path
  under `connected-apps` but a listing (GET) is refused. Paths are compared decoded with empty
  segments dropped. The capability checks the same in the script first, only to answer early.
  The relay's own answers carry `x-muppet-relay-refusal`, so its 403 (a guard or a cap, with the
  reason) isn't taken for the harness's.
- **Guards first.** Each call goes through the agent's guard list as the tool
  `mcp:<kind>/<key>/<tool> (<name>)` with its arguments as input, as a Claude Code tool call does.
  The gate takes the name from the harness's listing, so `no-email` sees a mail server added by
  URL, whose key is only an id. A refused call is not sent or counted.
- **Caps.** Counted by the gate when it lets a call go, whatever the answer. The agent's process is
  the ledger's one writer: it reads each day's file once and then counts in memory, so a script that
  edits or deletes the files (it can: scripts write the workspace) changes nothing until the agent
  restarts. The wake is the script's `x-muppet-wake-id` only while the agent runs that wake
  (`agentClaude`'s `started` and `ended`); any other id, or none, counts under one shared key, so a
  made-up id earns no calls. A ledger that can't be read is `upstream_failed`, not a throw.
- **Bounded reads.** An answer is read off the wire up to 4 MB; a longer one is given up
  (`upstream_failed`), never read whole. What is read is then cut to 256 KB as above.
- **Checked at run time.** A script can get around the types with JSON it parsed, so `kind` must be
  `app` or `custom` (`harnessKinds` in `guarded.ts`, tied to the harness spec) or `own` (`serverKinds`; a new kind is one more member) and a key one path segment (not `.`, `..`, nor holding `/` or `\`).
- **Spans:** `agent.mcp.servers`, `agent.mcp.tools`, `agent.mcp.search`, `agent.mcp.call`, with
  `mcp.server.kind`, `mcp.server.key`, `mcp.tool.name`, `mcp.outcome`, `mcp.duration_ms`,
  `mcp.result.bytes`, `mcp.truncated`; `agent.mcp.gate` with the server, the tool and its
  outcome, a child of the script's call (it takes the request's `traceparent`), and under it
  `agent.mcp.server_name`. Never arguments, queries or results. The span's `traceparent` goes on
  every request.
