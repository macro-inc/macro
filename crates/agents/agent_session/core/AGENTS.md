# agent_session_core

## What it is

Part of `agent_session` (see [the family's AGENTS.md](../AGENTS.md)): models, ports and services, with no direct concrete I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p agent_session_core --all-features --tests`

## Public contracts

`search::AgentSessionSearchMetadata` is the single declaration used by search
ports and session repositories. The facade reexports this crate as `domain`,
so `agent_session::domain::search::AgentSessionSearchMetadata` names the same
type. Keep its fields and the authorized-allowlist service contract together;
do not define a second transport or Search-owned copy.

The ACP version and managed workspace constants are declared here and
reexported at the facade root. Public in-memory test support remains gated by
the existing `test-utils` feature; consuming layer tests select it only as a
dev dependency.

Entity-access models and authorization ports come directly from
`entity_access_core` with defaults disabled and `ports` selected. The
existing session domain services retain authorization and audience policy.

Activity and message contracts are consumed from their actual Core crates
with defaults disabled; Messages keeps the explicit `ports` and `schema`
features. Admission uses the same neutral `ai_admission` port and errors,
while usage models come from `ai_usage_core`. Existing admission gates stay
in Core; concrete billing/message adapter activation stays at the facade and
adapters. Transitive purity still requires the dependency/feature checks.

Fold log, model, lifecycle, model_selection and testing contracts use the
actual agent_fold_core declarations with defaults disabled. The existing
Core test-utils feature forwards to agent_fold_core/test-utils. Session
facade and adapter CLI/default/DEV activation stays unchanged. Source-only
retargeting does not prove graph purity, package gates or actual replay.
