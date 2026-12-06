# feature_flags

Role model for `pattern-feature-flags`; keep it exemplary, change the skill when you change the shape.

Async flag loading for authenticated users or explicit global service contexts;
one load returns a stable `FlagSnapshot`, read synchronously after. Read
`README.md` first: load semantics, PostHog request/response rules and errors.
Which flag gates which feature lives at the call site. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

- `posthog.rs` makes one `/flags` request per load and sends the `environment`
  person property; each composition root wires it with its config's
  `environment`.
- `posthog_local.rs` evaluates named boolean flags in memory from polled
  definitions and fails closed on any condition it doesn't support.
- Failure direction is per flag, chosen by the caller: `disable-soup-sync-stream`
  and `disable-memory-refresh` keep running on a failed read, while
  `hosted_runtimes` disables new surfaces on failures and missing flags.
- Agent accounts follow their creator's `enable-agent-teammates`.
