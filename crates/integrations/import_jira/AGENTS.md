# import_jira

## What it is

Read-only Jira Cloud workspace inventory. Used by the reviewed workspace importer in `crates/integrations/import`.

## Start here

- `import_tracker_core::model`: the typed inventory and read port this crate implements.
- `src/client.rs`, `src/client/`: fixed reads, pagination and rate-limit handling.

## Boundaries

Provider adapters read only. Planning, authorization, approval and writes to
Macro belong to `import`; credentials belong to `connectors`.

## Checks

- `cargo test -p import_jira`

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
