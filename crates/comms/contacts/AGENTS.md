# contacts

Status: legacy — do not extend; depend on `contacts_core`, `contacts_inbound`
or `contacts_outbound` directly

## What it is

The `contacts` family's entry point: it re-exports its layers
(`contacts::domain` = `contacts_core`, `contacts::inbound` =
`contacts_inbound`, `contacts::outbound` = `contacts_outbound`). A crate that
depends on it rebuilds whenever any layer changes, so code that needs only one
layer names that layer crate.

## Boundaries

- Used by: the composition roots (`contacts_service`,
  `document_storage_service`, `authentication_service`, `email_service`,
  `agent_harness_service`) and `agent_tools`.

## Checks

- `cargo check -p contacts --all-features`
