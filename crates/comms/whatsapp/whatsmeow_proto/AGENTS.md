# whatsmeow_proto

Protobuf types of the `whatsmeow` port, generated at build time (`build.rs`: `protox`, pure
Rust with no `protoc`, then `prost-build`) from `proto/<goPackage>/*.proto`, copies of
whatsmeow's files at the revision pinned in `crates/comms/whatsapp/whatsmeow/AGENTS.md`. A separate crate
so the ~29k generated lines don't recompile with every edit to `crates/comms/whatsapp/whatsmeow`.

## Recipes

- Update the protos: copy whatsmeow's `proto/**/*.proto` over `proto/` at the new revision,
  keeping the directory layout (imports depend on it) and each MPL-2.0 header, and
  regenerate the Go-path aliases at the bottom of `src/lib.rs` (`waE2E` → `wa_e2e`) if a
  package was added.
