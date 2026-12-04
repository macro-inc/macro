# documents_core

## What it is

Document models, receipts-based access policy, lifecycle services, content
workflows and their ports.

## Boundaries

- Other split families are consumed through their core modules; preserve
  the same nominal receipts, billing admission errors and event types.
- `DocumentUrlSigningMode` supplies the per-call signing decision; the host
  wires its adapter through `CloudFrontConfig`. Existing clocks stay here.
- Enable `schema` for OpenAPI models used by HTTP adapters. `ai_tools`
  enables it for tool payloads.
- Service tests use their owning port mocks, never real HTTP clients.

## Checks

- `cargo test -p documents_core --all-features`
- Check with defaults disabled and with `service`, `schema`, and `ai_tools`
  enabled individually when changing feature wiring.
