# macro_rpc_build

The build-script half of `macro_rpc`, a build-dependency only: a service
crate's `build.rs` calls `macro_rpc_build::build()`, which compiles every
`.proto` under its `proto/` with `protox` (no `protoc`), generates tonic +
prost code (client and server, no transport), generates `<package>.macro_rpc.rs`
typed wrappers (`methods`, `Rpc`, `<Service>Rpc`, `<Service>RpcClient`,
`Authorized<Service>`), and writes the descriptor set exported as
`env!("MACRO_RPC_DESCRIPTOR_SET")`. Service crates pull everything in with
`macro_rpc::include_proto!("<package>")`. Recipe:
[Typed RPC services](../../../../docs/development/rpc.md).

## Gotchas

- Every `.proto` under `proto/` is compiled and served by reflection: keep
  drafts out of it.
- Identifier and path resolution in `src/codegen.rs` must stay aligned with
  `prost-build` (`to_snake`, `to_upper_camel`, `sanitize_identifier`) and
  `tonic-build` (`naive_snake_case` for `*_client`/`*_server` modules and raw
  proto method names for `<Method>Stream` associated types).
- Generated items must remain `#![deny(missing_docs)]`-safe and
  `clippy -D warnings`-clean even when included inside a private module.
- `<Service>RpcClient` generates typed wrappers for unary and bidirectional
  RPCs, while `Authorized<Service>` wraps all 4 streaming shapes; client- or
  server-only streaming callers use `.inner()`.
