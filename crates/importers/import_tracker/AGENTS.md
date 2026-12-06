# import_tracker

Read-only issue tracker contracts and the transport over a connected app's
API, used by the reviewed workspace importer in `crates/importers/import`. Planning,
authorization, approval and writes to Macro belong to `import`; credentials
belong to `connectors`. Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- Never accept arbitrary GraphQL or request paths from callers. Inventory
  never writes to the connected provider.
- Keep pagination complete and reject cursors that repeat instead of silently
  truncating a workspace.
- A 401/403 becomes `TrackerError::Forbidden` with a typed `ForbiddenReason`;
  the provider's text is dropped at the transport because it can name people.
- A provider whose refusals or rate-limit headers differ from Linear's says so
  on `Connections` (`with_forbidden_classifier`, `with_rate_limit_headers`),
  never in the shared transport: a reset read in the wrong unit would hold an
  account for days. `RateLimitHeaders`: `LinearMillis` (default),
  `UnixSeconds` (ClickUp), `RetryAfterOnly` (Asana).
- Google's 403 `userRateLimitExceeded`/`rateLimitExceeded` are rate limits,
  held and retried; its `insufficientPermissions` and HubSpot's
  `MISSING_SCOPES` are `ForbiddenReason::MissingScopes`; its
  `exportSizeLimitExceeded` is `ForbiddenReason::TooLarge`.
- `Session::read_bytes` downloads a fixed resource byte for byte with the
  same pacing and retries as `read`.
- `Session::uses_same_credential` lets a client check, after a long read,
  that the user still reads through the same vendor account.
