# Artifacts

Artifact documents hold immutable HTML versions, rendered through a trusted
frame on a separate content origin for each document.

- [Core](core/AGENTS.md) owns publishing, tokens, and content policy.
- [Inbound](inbound/AGENTS.md) serves the artifact API and content hosts.
- [Outbound](outbound/AGENTS.md) stores version metadata in Postgres and bytes
  in the document bucket.

## Gotchas

- Content hosts answer only the content router, before API, auth, or CORS
  middleware. Frame and page hosts must stay distinct.
- The host is the `Host` header's (what the load balancer routes on), never
  the URI authority's: an authority naming another host, when either is a
  content host, is refused 400 (`content_router::request_host`). Only HTTP/2
  without `Host` uses its `:authority`.
- File bytes are keyed by document ID and SHA-256. Permanent document deletion
  removes that prefix in DSS.
- Keep runtime v1 and the published frame message contract compatible.

## Checks

- Test all three crates with a migrated scratch MacroDB for outbound tests.
- [Architecture](../../../docs/architecture/artifacts.md)
