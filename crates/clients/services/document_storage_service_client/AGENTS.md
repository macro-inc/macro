# document_storage_service_client

Rust HTTP client for `document_storage_service` (DSS): one module per resource
adding methods to `DocumentStorageServiceClient`. Request and response types
live in `crates/types/models/shared_types`; failures map to `DssClientError`.

## Gotchas

- Two `reqwest::Client`s: `client` carries the internal auth header for
  service-to-service calls; `external_client` (via `external_request`) sends a
  caller's JWT instead. Don't mix them up.
- A third private, shared `lifecycle_client` bounds namespace purge to 30
  seconds and refuses redirects; build it once, never per deletion.
- Team vault namespace requests use internal authentication, trace
  propagation, a bounded timeout and no redirects. Only HTTP 204 is completed;
  keep typed busy/unavailable failures and reject every other status.
