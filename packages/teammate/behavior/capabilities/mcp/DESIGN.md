# mcp: tools through the teammate's Macro connections

The owner connects apps and MCP servers for the teammate in its Connections settings; the agent
harness holds the connections and their tokens and calls them as the teammate. This area is the
teammate's side: four functions (`servers`, `tools`, `search`, `call`) over the harness's
`/teammates/me/connected-apps` routes.

```
script ─ mcp.call ─ guards ─ caps (ledger) ─ relay /agent-harness/… ─ harness ─ the app's MCP server
```

| File         | What it holds                                                                            |
| ------------ | ---------------------------------------------------------------------------------------- |
| `config.ts`  | Routes, caps (200 a wake, 2000 a day; `mcpCallsPerWake`/`PerDay` in `agent.json`), limits. |
| `harness.ts` | The HTTP port: one `send`, the answers' schemas, and statuses mapped to failure values.  |
| `ledger.ts`  | Calls counted on disk per owner's day, by wake; the cap check. Pure but for the disk.     |
| `result.ts`  | A result cut to 256 KB (content first, then structured content). Pure.                   |
| `index.ts`   | The four functions, their spans, and the module.                                         |
| `context.ts` | The real ports: the SDK client's `agent-harness` address and key, the wake id, the disk. |

- **No tool per app.** Claude Code's tool list stays fixed; a connected app's tools are data the
  agent finds with `search`/`tools` and calls through one function. A new connection needs no
  restart and no change to the prompt.
- **No key here.** In a script's process the SDK client points at the relay with its capability, so
  the address and key `context.ts` reads are the relay's; the relay adds the agent's key.
- **Refusals are values.** 404 `not_found`, 429 `rate_limited` (it didn't run), 400/401/403
  `refused`, 5xx, unreachable, timeout or an unreadable answer `upstream_failed` (a call's outcome is
  then unknown). A tool's own `isError` stays an `ok` answer: the text is the tool's, and for an app
  the owner hasn't connected it says how to connect it, which the agent passes on.
- **Guards first.** Each call goes through the agent's guard list as the tool
  `mcp:<kind>/<key>/<tool>` with its arguments as input, as a Claude Code tool call does, so
  `no-email` refuses a mail app's send. A refused call is not sent or counted.
- **Caps.** Counted when sent, whatever the answer. The wake is the script's `MUPPET_WAKE_ID`;
  `bin/agent` from a shell counts as a wake of its own. Two scripts at once can pass a cap by the
  calls in flight: it bounds a runaway loop, it is not a meter.
- **Spans:** `agent.mcp.servers`, `agent.mcp.tools`, `agent.mcp.search`, `agent.mcp.call`, with
  `mcp.server.kind`, `mcp.server.key`, `mcp.tool.name`, `mcp.outcome`, `mcp.duration_ms`,
  `mcp.result.bytes`, `mcp.truncated`. Never arguments, queries or results. The span's
  `traceparent` goes on the request.
