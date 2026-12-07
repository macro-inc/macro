# documents_inbound

Document HTTP handlers, AI tools and attachment entry points over the core. Family guide: [`documents`](../AGENTS.md).

## Map

- `axum_router`: Axum router for document endpoints.
- `toolset`: Toolset inbound adapter for Documents.
- `attachment`: Attachment inbound adapter for the documents domain.

## Boundaries

- `axum_router::DocumentRejection<E>` owns HTTP responses for core errors;
  keep existing status/body/logging behavior and delegate admission HTTP
  mapping to its original `ai_admission` owner.
- The document router takes the `task_dedup_core` service interface. The
  document storage service supplies the PostgreSQL-backed pipeline.
- `axum_router` remains a public module for the storage OpenAPI paths.
- `test_claims` decodes real JWTs only for tests; core claims stay private.
- Wrap existing HTTP client handles with `documents_outbound::clients`
  where a core port is required.
- The discussion tools and the text-comment route keep `MessageError::Contended`
  as a 503 with `Retry-After: 1`.

## Checks

- `cargo test -p documents_inbound --all-features`
- Verify generated storage schemas after changing DTO documentation or
  OpenAPI definitions.
