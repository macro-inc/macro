# static_file_service (sfs)

Uploads, stores and serves file attachments for documents, email and chat:
DynamoDB holds metadata, S3 holds bytes, presigned URLs handle upload. What a
file is attached to belongs to callers (`models_sfs` references).

## Gotchas

- A file stays pending in DynamoDB until the S3 create event
  (`src/api/event/s3_create.rs`) marks it uploaded; a client finishing a
  presigned PUT doesn't update file state.
- A presigned URL limits size only when the caller sets `content_length`,
  which signs that exact size into the URL; without it any size uploads.
- Every route runs behind `agent_correlation::inbound::enforce_signed_scope`:
  a code-mode or routine dry-run credential is refused (403) outside the scope
  it signs. With no database here, it checks the signed claim, not stored
  correlation; keep new routes inside `app`.
- `tree_trace` and `dynamodb_client_test` are test-only Cargo features; never
  enable them in a deployed build.
