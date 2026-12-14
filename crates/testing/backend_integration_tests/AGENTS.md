# backend_integration_tests

## What it is

Integration tests that compose inbound and outbound adapters across backend
families in-process.

## Start here

- `tests/agent_code_mode/` exercises the Deno examples and Jev route evaluation.
- `tests/agent_harness/`, `tests/bots/`, and `tests/scheduled_action/` exercise
  the conversation journal, Cursor manager, bot router, and event-driven routines.
- `tests/crm/`, `tests/access_requests/`, and `tests/whatsapp_linked/` exercise
  pipelines and backfills, access workflows, and WhatsApp HTTP routes.

## Checks

- `just rust-test -p backend_integration_tests --test <target>` runs one suite.
  For database suites, unset `SQLX_OFFLINE` and use an isolated local MacroDB.
- `crm_http` covers authorization, previews, merged aliases, contact pagination,
  email policy, and privacy through the CRM HTTP adapter. It shares test-only
  fixtures with the repository tests in `crates/databases/crm/tests/support/`.
- `crm_http::company_aliases::merged_panel_history` composes real activity and
  access adapters for company/contact merge history, limits and denial cases.
- `documented_examples` and `entity_route_evaluation` are ignored by default.
  The former uses the pinned Deno runtime. The latter calls Jev and needs its API key.
