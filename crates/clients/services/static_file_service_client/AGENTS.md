# static_file_service_client

The HTTP client for the static file service: put, get and delete a file by key
with `x-internal-auth-key`, and `read_file_range` through the distribution's
`/file/{id}` with a `Range` header (a server that ignores the range is read only
to the range's end). What gets uploaded belongs to `crates/documents/static_file` and
`crates/ai/primitives/attachment`.

## Checks

- `cargo test -p static_file_service_client --all-targets` (`SQLX_OFFLINE` unset).

## Gotchas

- reqwest sends an empty body with no `Content-Length`, and S3 refuses a
  presigned PUT without one (411). Set the header on every upload to a
  presigned URL, as `put_file.rs` does.
- A reqwest error prints its request URL, and an upload URL's query holds the
  presigned credentials. `put_file.rs` strips every reqwest error with
  `without_url()` before it leaves the client; keep that on new requests.
- `examples/delete_file.rs` is a destructive operator example: it requires
  `--env <local|dev|prod>`, `--internal-api-key-file <PATH>`, and interactive
  confirmation (or `--yes`), resolves fixed per-environment defaults via
  `StaticFileServiceUrl::default_for_environment`, refuses ambient overrides,
  and builds the client with `try_new_without_redirects`.
