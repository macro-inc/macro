# sha_cleanup_worker

Deletes S3 objects whose SHA sits in the `bucket:sha-delete` Redis set once no
`"BomPart"` row references them; otherwise writes the count back to the `sha:`
counter. Adding SHAs and reference counting happen wherever documents and
attachments are written.

## Checks

- `just rust-test -p sha_cleanup_worker` needs the local Postgres and
  Redis/macrocache up (`README.md`).

## Gotchas

- Counters written back here take `macro_sha_count_client::SHA_REFERENCE_TTL`
  in the same MULTI/EXEC; never write a `sha:` key without an expiry.
- `cargo run --features local` bypasses all AWS calls and returns dummy data:
  use it only for wiring checks, not to verify real deletes.
- Runs on a schedule through `services/worker_trigger_service`'s ECS `RunTask`,
  not as a continuously running binary.
