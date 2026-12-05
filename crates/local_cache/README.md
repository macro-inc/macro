# crates/local_cache

## What it is

The on-device GraphQL cache that the web app (through wasm) and the Tauri app
run, and the Soup filter compilers it evaluates. Layer: `client` in
[`.config/layers.toml`](../../.config/layers.toml); every crate stays wasm-safe
and out of hakari's workspace-hack. How it works:
[GraphQL cache](../../docs/architecture/graphql-cache.md).

## Crates

| Crate | What it is |
| --- | --- |
| [`cache-bench`](cache_bench/AGENTS.md) | The repeatable measurement for the client GraphQL cache engine (`cache-core` on `cache-turso`) over production-size datasets. |
| [`cache-core`](cache_core/AGENTS.md) | The normalized GraphQL cache engine: pure, native-tested core shared by every storage backend and host (web, Tauri). |
| [`cache-diff-fuzz`](cache_diff_fuzz/AGENTS.md) | A differential fuzzer that runs the same seeded operations through two builds of the cache and compares responses and tables. |
| [`cache-schema`](cache_schema/AGENTS.md) | Schema metadata (`Schema`) derived from the GraphQL SDL, re-exported as `cache_core::meta`. |
| [`cache-turso`](cache_turso/AGENTS.md) | The Turso storage adapter for `cache-core`: native for tests and Tauri, OPFS-backed on wasm32. |
| [`cache-wasm`](cache_wasm/AGENTS.md) | The browser-only wasm-bindgen shell exposing the cache as a `CacheEngine` JS class to the web worker glue. |
| [`item_filter_index`](item_filter_index/AGENTS.md) | Compiles `EntityFilterAst` filter trees into the `predicate_index` IR that decides flat Soup eligibility (package `item-filter-index`). Wasm-safe. |
| [`predicate_index`](predicate_index/AGENTS.md) | The storage-neutral predicate-index IR (package `predicate-index`) that Soup filters compile into and the cache evaluates. |
| [`soup_filter_cache_adapter`](soup_filter_cache_adapter/AGENTS.md) | The Soup host adapter for the on-device cache: compiles GraphQL Soup-filter queries to the cache's query and projection IR (package `soup-filter-cache-adapter`). |
| [`soup_filter_projection`](soup_filter_projection/AGENTS.md) | Soup projection helpers and the versioned wire format for an entity's filterable facts, shared by server and client cache (package `soup-filter-projection`). |
| [`turso-opfs`](turso_opfs/AGENTS.md) | A browser-only Turso `Clock`/`IO`/`File` adapter over a worker's Origin Private File System. |

## Recipes

- Add a crate here: create `crates/local_cache/<name>` with its own `AGENTS.md`
  (from `.agents/templates/AGENTS.md`), add it to the root `members`, keep it
  out of hakari, and run `cargo x deps`. Add it to the table above.
