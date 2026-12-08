# macro_rpc_build

The build-script half of `macro_rpc`, a build-dependency only: a service
crate's `build.rs` calls `macro_rpc_build::build()`, which compiles every
`.proto` under its `proto/` with `protox` (no `protoc`), generates tonic +
prost code (client and server, no transport) and writes the descriptor set,
whose path the crate reads as `env!("MACRO_RPC_DESCRIPTOR_SET")`. It pins the
code generation versions and settings for every service. Recipe:
[Typed RPC services](../../../../docs/development/rpc.md).

## Gotchas

- Every `.proto` under `proto/` is compiled and served by reflection: keep
  drafts out of it.
- Add an option only when a service needs one; every service generates the
  same way today.
