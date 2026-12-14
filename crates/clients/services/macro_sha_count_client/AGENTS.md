# macro_sha_count_client

Redis reference counts for content-addressed file blobs (`sha:` keys) and the
`bucket:sha-delete` set of SHAs that may be ready for cleanup. Counters are a
cache: `"BomPart"` rows are the truth, and `sha_cleanup_worker` recounts them
before deleting a blob. This crate never deletes blobs.

## Checks

- `just rust-test -p macro_sha_count_client` (Redis at `REDIS_URI`, default
  `redis://127.0.0.1:6379`).

## Gotchas

- Every `sha:` counter expires `SHA_REFERENCE_TTL` (30 days) after its last
  increment. Set the expiry in the same MULTI/EXEC as any write that can create
  a counter, or the key lives forever in the shared cache, where volatile-lru
  cannot evict it (the 2026-10-28 OOM). A missing counter only makes the next
  upload re-send that part.
- `release_shas` collapses duplicate SHAs into per-SHA counts before
  decrementing: releasing a SHA twice in one call removes two references, so
  pass every BOM reference, not a deduplicated set.
