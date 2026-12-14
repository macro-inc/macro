# predicate_index

## What it is

Part of the client GraphQL cache: the storage-neutral predicate-index IR
(package `predicate-index`): tokens, expressions, index documents and queries,
with the limits every profile compiler and storage backend must respect. It
has no Soup or storage knowledge; `item_filter_index` compiles Soup filters
into it and the cache crates evaluate it.

## Start here

- `src/lib.rs`: the IR types and the `MAX_*` limits.

## Boundaries

- Depends on: nothing in the workspace; wasm-safe.
- Used by: the `cache-*` crates, `item_filter_index`,
  `soup_filter_projection`, `soup_filter_cache_adapter`, `graphql_soup`,
  `complete_graph` and the Tauri `graphql_cache_plugin`.

## Checks

- `just rust-test -p predicate-index`
