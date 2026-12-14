# cache-bench

Repeatable measurement for the client GraphQL cache engine: production-size
datasets from the app's own documents and schema, so the native engine and the
browser engine on OPFS replay the same bytes. Native replay lives in
`apps/web/tauri/graphql_cache_plugin/src/engine/test/` (`bench`, `channels`,
`contention`; their module docs list the `CACHE_BENCH_*` variables).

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

- Channels (`chat` tier) and contention: the same test with `--exact`
  `engine::test::channels::native_channel_batches_bench` or
  `engine::test::contention::native_contention_bench`.
- Browser: `just build-cache-wasm`, build with `browser-test/bench.vite.config.ts`,
  package with `apps/web/scripts/cache-wasm/cli.ts package-dist`, run
  `bench-runner.ts` (`--burst N`: reads while N network writes are queued).
- Parity: run `native_cache_parity_dump` (`CACHE_BENCH_DUMP=<file>`) on old and
  new code over one seeded database and `cmp` the dumps.
- A/B: alternate builds over one seeded database, two rounds each; compare
  p50s only within one machine and one dataset.

## Checks

- `just rust-test -p cache-bench` and the `check` command above.
- Mail tab inputs, from `apps/web`: `bun run test --
  src/features/email-view/queries/cache-bench-mail-tabs.test.ts`
  (`UPDATE_CACHE_BENCH_TABS=1` regenerates `bench-mail-tabs.json`).

## Gotchas

- OPFS belongs to the origin: rerun a seeded profile on the same `--port`, or
  it opens an empty database while `.seeded` skips the seed.
- Seeds are deterministic per tier and `--seed`; regenerate, never edit.
- Use `CACHE_BENCH_READ_GAP_MS` for contended reads; back-to-back reads skew.
- Numbers are relative; production timings come from `graphql_cache.*` spans.

`crates/client/cache-core/AGENTS.md`, [client crates](../../clients/AGENTS.md)
