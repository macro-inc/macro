# agent_preview

Lets other people view an agent session's dev server live: leases an
entity-authorized preview and proxies HTTP/WebSocket (including Vite HMR) over
a stock OpenSSH reverse tunnel. Hosted only by `agent_harness_service`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- Every host heartbeats its private HTTP endpoint every 10 seconds; expired
  owners are offline after 45 seconds. Preview IDs fence replacement and
  cleanup.
- Public peers must be mutually reachable; destinations come only from the
  shared replica registry. A hop marker only prevents loops and never grants
  auth.
- Queue owner-side per-preview HTTP streams for Vite module fan-out
  (`inbound/src/http.rs`); replica-wide unauthenticated forwarding admission
  rejects overload before dialing, to bound waiting requests and sockets.
- Live transports stay in the process; Postgres holds only metadata, credential
  hashes and fenced SSH ownership.
