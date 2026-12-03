# agent_session_core

## What it is

Part of `agent_session` (see [the family's AGENTS.md](../AGENTS.md)): models, ports and services, with no direct concrete I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the other layers of the family and callers that need its models or ports.

## Checks

- `cargo check -p agent_session_core --all-features --tests`

## Public contracts

`search::AgentSessionSearchMetadata` is the single declaration used by search
ports and session repositories. Keep its fields and the authorized-allowlist service contract together;
do not define a second transport or Search-owned copy.

The ACP version and managed workspace constants are declared in core. Public in-memory test support remains gated by
the existing `test-utils` feature; consuming layer tests select it only as a
dev dependency.

Entity-access models and authorization ports come directly from
`entity_access_core`. The
existing session domain services retain authorization and audience policy.

Activity and message contracts are consumed from their actual Core crates
with defaults disabled; Messages keeps the explicit `ports` and `schema`
features. Admission uses the same neutral `ai_admission` port and errors,
while usage models come from `ai_usage_core`. Existing admission gates stay
in core.

Fold log, model, lifecycle, model_selection and testing contracts use the
actual agent_fold_core declarations with defaults disabled. The existing
Core test-utils feature forwards to `agent_fold_core/test-utils`.
