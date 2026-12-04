# cache-bench

## What it is

The repeatable measurement for the client GraphQL cache engine (`cache-core` on
`cache-turso`). It generates production-size datasets (the responses the app's
backfill lanes and views write) from the app's own documents and schema, so the
native engine and the browser engine on OPFS replay the same bytes.

## Start here

- `src/dataset.rs`: tiers (`tiny`, `p50`, `p90`, `chat`) and which ops each lane
  writes, including the foreground variants each run rotates through.
- `src/faker.rs`: fills any selection set from the schema; `src/check.rs` proves
  every op projects completely.
- Native replay: `apps/web/tauri/graphql_cache_plugin/src/engine/test/bench.rs`,
  and the `channels` and `contention` modules beside it; their module docs list
  the `CACHE_BENCH_*` variables.
- Browser replay:
  `apps/web/src/lib/graphql-cache/worker/browser-test/bench-runner.ts`.

## Recipes

From the repository root, inside `nix develop`:

```sh
(cd apps/web && node src/lib/graphql-cache/worker/browser-test/bench-documents.ts <docs>)
cargo run --release -p cache-bench -- generate --tier p90 --documents <docs> \
  --schema static_assets/schema.graphql --out <data>
cargo run --release -p cache-bench -- check --data <data>
CACHE_BENCH_DATA=<data> CACHE_BENCH_REUSE=1 CACHE_BENCH_RUNS=5 \
  nix develop .#tauri-linux --command cargo test --release \
  --manifest-path apps/web/tauri/Cargo.toml -p graphql_cache_plugin --lib -- \
  --ignored --nocapture native_cache_bench
```

- Channel batches (`chat` tier) and contention: the same test command with
  `--exact engine::test::channels::native_channel_batches_bench` or
  `engine::test::contention::native_contention_bench`.
- Browser: from `apps/web`, `just build-cache-wasm`, build the bench page with
  `apps/web/src/lib/graphql-cache/worker/browser-test/bench.vite.config.ts`,
  package it with `apps/web/scripts/cache-wasm/cli.ts` (`package-dist`), then
  run the bench runner with `--data <data> --runs 5 --out <file>`.
- Prove a read change returns the same rows: run `native_cache_parity_dump`
  (`CACHE_BENCH_DUMP=<file>`) on old and new code over one seeded database and
  `cmp` the dumps.
- A/B a change: alternate old and new builds over one seeded database, two
  rounds each; compare p50s only within one machine and one dataset.

## Checks

- `cargo test -p cache-bench` and the `check` command above.
- Mail tab inputs: from `apps/web`, `bun run test --
  src/features/email-view/queries/cache-bench-mail-tabs.test.ts`;
  `UPDATE_CACHE_BENCH_TABS=1` regenerates
  `apps/web/src/lib/graphql-cache/worker/browser-test/bench-mail-tabs.json`.

## Gotchas

- A browser profile's OPFS belongs to its origin: rerun a seeded profile on the
  same `--port`, or it opens an empty database while the `.seeded` marker skips
  the seed (every Mail read then answers `incomplete`).
- The seed is deterministic for a tier and `--seed`; regenerate datasets after
  schema or document changes, never edit them.
- Use `CACHE_BENCH_READ_GAP_MS` for contended reads so they arrive independently
  of the hydrates, as a person's do; back-to-back reads skew the median.
- Numbers are relative to this harness, not production: production read timings
  come from the `graphql_cache.*` spans.

## Related

- Docs: `crates/client/cache-core/AGENTS.md`, [client crates](../README.md)
