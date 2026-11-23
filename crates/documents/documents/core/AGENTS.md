# documents_core

## What it is

Document models, receipts-based access policy, lifecycle services, content
workflows and their ports. The facade reexports this crate as `domain`.

## Boundaries

- Other split families are consumed through their core modules; preserve
  the same nominal receipts, billing admission errors and event types.
- `DocumentUrlSigningMode` supplies the per-call signing decision; the host
  wires its adapter through `CloudFrontConfig`. Existing clocks stay here.
- `ai_tools` implies the existing `axum` compatibility feature for token
  encoding and schema derives; this core feature has no HTTP framework
  dependency. Keep its payload pure when changing feature wiring.
- Service tests use their owning port mocks, never real HTTP clients.

## Checks

- `cargo test -p documents_core --all-features`
- Check minimal model, `ports`, `service`, `schema` and AI feature sets
  individually when changing dependency/feature ownership.
