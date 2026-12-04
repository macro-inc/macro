# import_tracker

## What it is

Shared read-only issue tracker contracts and the transport over a connected app's API. Used by the reviewed workspace importer in `crates/import`.

## Start here

- `src/domain/`: source-neutral typed inventory and ports.
- `src/outbound/`: fixed reads, pagination and rate-limit handling.

## Boundaries

Provider adapters read only. Planning, authorization, approval and writes to
Macro belong to `import`; credentials belong to `connectors`.

## Checks

- `cargo test -p import_tracker`

## Gotchas

Never accept arbitrary GraphQL or request paths from callers. Inventory never
writes to the connected provider. Keep pagination complete and reject cursors
that repeat instead of silently truncating a workspace.
A 401/403 becomes `TrackerError::Forbidden` with a typed `ForbiddenReason`;
the provider's text is dropped at the transport because it can name people.
A provider whose refusals or rate-limit headers differ from Linear's says so on
`Connections` (`with_forbidden_classifier`, `with_rate_limit_headers`), never
in the shared transport: a reset read in the wrong unit would hold an account
for days. `RateLimitHeaders`: `LinearMillis` (the default), `UnixSeconds`
(ClickUp), `RetryAfterOnly` (Asana, which sends only `Retry-After`).
`Session::read_bytes` downloads a fixed resource byte for byte (file contents,
exports) with the same pacing and retries as `read`. Google's 403
`userRateLimitExceeded`/`rateLimitExceeded` are rate limits, held and retried;
its `insufficientPermissions` and HubSpot's `MISSING_SCOPES` are
`ForbiddenReason::MissingScopes`; its `exportSizeLimitExceeded` is
`ForbiddenReason::TooLarge`.
`Session::uses_same_credential` lets a client check, after a long read, that
the user still reads through the same vendor account.
