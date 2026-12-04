# properties_service

A composition shim: binds the `properties` crate's axum router to concrete
adapters (Postgres repo, MacroAuthorization, SQS notification ingress) for
`document_storage_service`. Routes and domain logic live in `properties`.

## Gotchas

- `README.md` describes an older shape with service-owned logic
  (`properties_db_client`, `local_auth`) that no longer exists; trust the code.
