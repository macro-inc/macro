# mcp: tools through the teammate's Macro connections

The owner connects apps and MCP servers for the teammate in its Connections settings; the agent
harness holds the connections and their tokens and calls them as the teammate. This area is the
teammate's side: four functions (`servers`, `tools`, `search`, `call`) over the harness's
`/teammates/me/connected-apps` routes.

```
script ─ mcp.call ─ guards, caps (early) ─ relay: gate.ts (guards, caps, counted) ─┬ /agent-harness/… ─ harness ─ the app
                                                                                   └ /local/mcp-stdio/<name>/… ─ stdio.ts ─ stdio server (sandboxed)
```

The image may also allow local stdio MCP servers (`MUPPET_MCP_STDIO_CATALOG_JSON`, the
`mcpStdioCatalog` option in `nix/macro-box/_agent.nix`). The agent reports the catalog's names and
descriptions at boot (`PUT /teammates/me/stdio-servers`, failure traced and logged, not fatal; the
gate refuses that route to scripts, so only the agent's process reports); the owner turns each on in
Connections settings. `servers` lists, as kind `stdio`, what the relay's `GET /local/mcp-stdio` gives:
the catalog's names the owner turned on.

| File         | What it holds                                                                            |
| ------------ | ---------------------------------------------------------------------------------------- |
| `config.ts`  | Routes, caps (200 a wake, 2000 a day; `mcpCallsPerWake`/`PerDay` in `agent.json`), limits. |
| `harness.ts` | The HTTP port: one `send`, the answers' schemas, and statuses mapped to failure values.  |
| `guarded.ts` | What a server and a call are to the guards and caps: kinds, keys, the tool name, `admit`. |
| `gate.ts`    | The relay's gate, in the agent's process: where the guards and caps hold.                |
| `ledger.ts`  | Calls per owner's day, by wake: files a script reads, held in memory by the agent.       |
| `result.ts`  | A result cut to 256 KB (content first, then structured content). Pure.                   |
| `index.ts`   | The four functions, their spans, and the module.                                         |
| `stdio.ts`   | The stdio host behind the relay's local route `/local/mcp-stdio/`: running wakes, sessions, the list. |
| `context.ts` | The real ports: the SDK client's `agent-harness` address and key, the wake id, the disk. |

`context/stdio.ts` starts one server (the MCP SDK's stdio client, under `Base.sandbox` with
`--die-with-parent`, from a cleared environment); `context/index.ts` builds the host and the gate
with the agent's relay.

- **No tool per app.** Claude Code's tool list stays fixed; a connected app's tools are data the
  agent finds with `search`/`tools` and calls through one function. A new connection needs no
  restart and no change to the prompt.
- **No key here.** In a script's process the SDK client points at the relay with its capability, so
  the address and key `context.ts` reads are the relay's; the relay adds the agent's key.
- **Refusals are values.** 404 `not_found`, 429 `rate_limited` (it didn't run), 400/401/403
  `refused`, 5xx, unreachable, timeout or an unreadable answer `upstream_failed` (a call's outcome is
  then unknown). A tool's own `isError` stays an `ok` answer: the text is the tool's, and for an app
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
  `app`, `custom` or `stdio` and a key one path segment (not `.`, `..`, nor holding `/` or `\`).
- **Stdio servers live in the agent's process.** A script's process is short and sandboxed; the
  agent's keeps one client per server per running wake, started on first use (the script sends its
  wake in `x-muppet-wake-id`), stopped when the wake ends. The host keeps its own set of running
  wakes (`started`/`ended`), so a request naming none, a made-up id or an ended wake gets a server
  for itself alone, and a fresh id buys no restarts: a crash is restarted once per wake, then
  refused (502). Under bwrap a server dies with its sandbox (`--die-with-parent`); what it starts
  itself shares the agent's pid namespace and is the server's to stop. Each request re-reads
  `GET /teammates/me/stdio-servers`, so the owner turning one off applies at once (403
  `not_enabled`, `not_connected` to the agent); a name not in the image's catalog is 404. A search
  doesn't start them: they are in `unsearched`. Their calls pass the gate like an app's.
- **Spans:** `agent.mcp.servers`, `agent.mcp.tools`, `agent.mcp.search`, `agent.mcp.call`, with
  `mcp.server.kind`, `mcp.server.key`, `mcp.tool.name`, `mcp.outcome`, `mcp.duration_ms`,
  `mcp.result.bytes`, `mcp.truncated`; `agent.mcp.gate` with the server, the tool and its
  outcome; `agent.mcp.stdio.start` and `agent.mcp.stdio.report`. Never arguments, queries or results. The span's
  `traceparent` goes on the request.
