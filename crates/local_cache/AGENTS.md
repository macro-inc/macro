# crates/local_cache

The on-device GraphQL cache that the web app (through wasm) and the Tauri app
run: `cache-core`, its storage (`cache-turso`, `turso-opfs`), schema metadata,
the wasm shell, the bench and fuzzer, the `predicate_index` IR, and the Soup
filter compilers it evaluates (`item_filter_index`, `soup_filter_projection`,
`soup_filter_cache_adapter`). How it works:
[GraphQL cache](../../docs/architecture/graphql-cache.md). Channel timelines:
[channel timeline cache](../../docs/architecture/channel-timeline-cache.md); after
changing `seq` admission, raise `PROPTEST_CASES` for `cache_core/tests/channel_model.rs`.

Layer: `client` in [`.config/layers.toml`](../../.config/layers.toml). These
crates stay wasm-safe and out of hakari's workspace-hack; `cargo x deps`
reports edges that break it.

Crates: [`cache-bench`](cache_bench/AGENTS.md), [`cache-core`](cache_core/AGENTS.md), [`cache-diff-fuzz`](cache_diff_fuzz/AGENTS.md), [`cache-schema`](cache_schema/AGENTS.md), [`cache-turso`](cache_turso/AGENTS.md), [`cache-wasm`](cache_wasm/AGENTS.md), [`item_filter_index`](item_filter_index/AGENTS.md), [`predicate_index`](predicate_index/AGENTS.md), [`soup_filter_cache_adapter`](soup_filter_cache_adapter/AGENTS.md), [`soup_filter_projection`](soup_filter_projection/AGENTS.md), [`turso-opfs`](turso_opfs/AGENTS.md).

Each crate's own `AGENTS.md` covers it; the full table with one line per crate, and this group's notes, are in [README.md](README.md).
