# document_storage_service_client

Rust HTTP client for `document_storage_service` (DSS): one module per resource
adding methods to `DocumentStorageServiceClient`. Request and response types
live in `crates/types/models/shared_types`; failures map to `DssClientError`.

## Gotchas

- Two `reqwest::Client`s: `client` carries the internal auth header for
  service-to-service calls; `external_client` (via `external_request`) sends a
  caller's JWT instead. Don't mix them up.
- Account and team lifecycle operations use `document_storage_rpc`.
