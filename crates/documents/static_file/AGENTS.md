# static_file

## What it is

Shared infrastructure for attachments and uploads: a pure port for reading
static file content types and bytes, with attachment and CDN adapters. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Start here

- `core/src/ports.rs`: the `StaticFileRepo` port callers depend on.
- `inbound/src/attachment.rs` (feature `attachment`): adapts `attachment`
  entities onto the port.
- `outbound/src/sfs_client.rs`: `CdnStaticFileRepo` reads
  content types with HEAD and bytes with GET through reqwest at the CDN URL.

## Scope

- Owns: the port abstraction between "something references a static file" and
  "static file service resolves/serves it."
- Not here: the static file service's upload/delete HTTP client →
  `crates/clients/services/static_file_service_client`; attachment storage/lifecycle →
  `crates/ai/primitives/attachment`.

## Boundaries

- `static_file_core` depends only on `anyhow` and `mime`; model/port users
  can select it directly without the adapters.
- `static_file_inbound` implements the attachment port (feature `attachment`);
  `static_file_outbound` owns reqwest.
- Used by: `crates/ai/primitives/agent_tools`, `crates/ai/sessions/agent_trigger`, `services/agent_harness_service`,
  `services/agent_trigger_service`.

## Recipes

- Resolve a new kind of static file reference: `core/src/ports.rs` (port
  method) → `inbound/src/attachment.rs` or a new inbound adapter → composition
  root wiring the outbound adapter.

## Checks

- Test `static_file_core`, `static_file_inbound`, and `static_file_outbound`
  separately, including the attachment adapter.
- Check the existing attachment consumers individually; there are no DB tests.

## Related

- Rules: `.agents/rules/rust/architecture.md`
