# frecency

Status: legacy — do not extend; depend on `frecency_core`, `frecency_outbound`
or `frecency_inbound` directly

## What it is

The `frecency` family's entry point: it re-exports its layers
(`frecency_core` = `frecency_core`, `frecency_outbound` =
`frecency_outbound`, `frecency_inbound` = `frecency_inbound`). Any crate that
depends on it rebuilds whenever any layer changes, so code that needs only one
layer names that layer crate.

## Boundaries

- Used by: the composition roots (`document_storage_service`,
  `agent_harness_service`, `email_service`, `connection_gateway`),
  `agent_tools`, and the test builds of `email`, `soup` and `reminders`.

## Checks

- `cargo check -p frecency_core -p frecency_inbound -p frecency_outbound --all-features`
