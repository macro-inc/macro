# cache-schema

The client GraphQL cache's schema metadata (`Schema`), parsed from the SDL and
read by every engine; `cache-core` re-exports it as `cache_core::meta`, the path
engine code uses. It owns the artifact's identity hash, the compatibility epoch
and the embedded `static_assets/schema.graphql`. `cache-wasm`'s `build.rs`
encodes the tables and hash at build time; the worker rebuilds the schema with
`Schema::from_build_output`.

## Checks

- `just rust-test -p cache-schema`
- A change to the artifact's shape: `just rust-test -p cache-wasm` on wasm
  (`apps/web`'s cache wasm tests) compares the build-time tables with a parse.

## Gotchas

- Keep this crate free of `cache-core` and `database_sql`: it is a build
  dependency of `cache-wasm`, and `database_sql` is a cdylib whose unhashed
  output files collide when a native build compiles it twice.
- A change to the artifact's shape or the epoch makes every cache's stored
  schema unreadable, so every cache drops its records on its next open
  (`cache_core::schema_change`). A GraphQL field or type change needs no epoch
  bump: the open drops only the changed types' records.
