# sqlx-core 0.8.6, with the `num_idle` underflow fix

In the published 0.8.6, `PoolInner::release` pushes a returned connection onto
`idle_conns` and releases its semaphore permit before incrementing `num_idle`.
A concurrent `try_acquire` / `pop_idle` can pop that connection and run
`num_idle.fetch_sub(1)` before the increment lands; when `num_idle` is 0, the
`usize` wraps to `usize::MAX`.

The pool's background maintenance task iterates `for _ in 0..pool.num_idle()`
with a fully synchronous loop body once `idle_conns` drains. A single wrapped
read of `usize::MAX` spins ~10^19 iterations without yielding, pinning a Tokio
worker thread at 100% CPU and hanging shutdown.

This copy backports upstream's fix (`transact-rs/sqlx#4289`, fixing `#3645`):

- `PoolInner::release` increments `num_idle` before pushing to `idle_conns` and
  releasing the permit, so every completed `pop` is preceded by its matching
  `fetch_add`.
- `PoolInner::pop_idle` uses a saturating `fetch_update` decrement so a stray
  decrement can never wrap `usize`.
- `spawn_maintenance_tasks` caps its sweep count at `pool.options.max_connections`
  so the non-yielding loop can never spin unboundedly even if `num_idle` were
  ever corrupted.
- Adds the upstream multi-threaded stress test `underflow_tests` in
  `src/pool/inner.rs`, adapted to 0.8.6's `AnyConnectionBackend` signatures and
  with `.max_lifetime(None).idle_timeout(None)` so it needs no runtime.

Nothing else differs from the published crate, except that:

- `Cargo.toml` lists the authors by name only so the repository's PII scan does
  not flag email addresses.
- `src/lib.rs` allows the `deprecated`, `dead_code`, and
  `mismatched_lifetime_syntaxes` warnings the published crate builds with.
  Cargo caps a crates.io dependency's warnings but not a path dependency's, and
  the workspace builds with `-Dwarnings`.

Drop this copy, and its `[patch.crates-io]` entry, once the workspace upgrades
to a `sqlx` release containing `transact-rs/sqlx#4289` (0.9.x). The tests that
guard this copy are:

- `pool_release_try_acquire_stress_never_underflows_num_idle`
  (`crates/platform/db/readonly_pool/src/test.rs`), which runs in `main`
  nextest (`cloud_storage_tests`) and in PR CI (`code_check_cloud_storage`).
- `pool::inner::underflow_tests::release_try_acquire_stress_never_underflows_num_idle`
  (`vendor/sqlx-core/src/pool/inner.rs`).
