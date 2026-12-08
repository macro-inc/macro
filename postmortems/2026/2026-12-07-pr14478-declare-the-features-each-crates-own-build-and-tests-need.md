---
pr: 14478
title: "fix(cargo): declare the features each crate's own build and tests need"
date: 2026-12-07
area: "cargo"
crates:
  - "email_api_client_outbound"
  - "agent_egress_outbound"
  - "agent_inmem_outbound"
  - "agent_tools"
  - "agent_trigger_outbound"
  - "claude_fold"
  - "codex_fold"
  - "database_webhooks_outbound"
  - "email_reply_writer_inbound"
  - "entity_basic_types"
  - "granola_sync_outbound"
  - "import_attio_outbound"
  - "import_hubspot_outbound"
  - "import_notion_outbound"
  - "universal_input_inbound"
paths:
  - "Cargo.lock"
  - "crates/ai/folds/claude_fold/Cargo.toml"
  - "crates/ai/folds/codex_fold/Cargo.toml"
  - "crates/ai/primitives/agent_tools/Cargo.toml"
  - "crates/ai/primitives/universal_input/inbound/Cargo.toml"
  - "crates/ai/sessions/agent_inmem/outbound/Cargo.toml"
  - "crates/ai/sessions/agent_trigger/outbound/Cargo.toml"
  - "crates/ai/teammates/agent_egress/outbound/Cargo.toml"
  - "crates/databases/database_webhooks/outbound/Cargo.toml"
  - "crates/email/email_api_client/outbound/Cargo.toml"
  - "crates/email/email_reply_writer/inbound/Cargo.toml"
  - "crates/importers/import_attio/outbound/Cargo.toml"
  - "crates/importers/import_hubspot/outbound/Cargo.toml"
  - "crates/importers/import_notion/outbound/Cargo.toml"
  - "crates/integrations/granola_sync/outbound/Cargo.toml"
  - "crates/types/models/entity_basic_types/Cargo.toml"
severity: ci
source: written
---

# fix(cargo): declare the features each crate's own build and tests need

[#14478](https://github.com/macro-inc/macro/pull/14478), opened 2026-12-07.

## Symptom

`cargo test -p email_api_client_outbound --all-features` did not compile on
main: its Outlook calendar tests import `calendar_events_outbound::pg`, which
was compiled out. Workspace builds and PR CI passed.

## Root cause

When the crates were split into layer packages, several dev-dependencies that
turned on test features (`test-utils`, `test-fakes`, `postgres`) were not
carried over, and a few libraries never declared a feature they use
(`macro_user_id/sqlx`, `ai_admission/http`, `document_sub_type/schema`). Cargo
unifies features across the workspace, so another package always enabled them
in workspace builds and CI; building one package alone exposed the gap.

## Fix

Fifteen manifests declare the features they use: test-only dev-dependencies
matching the pre-split crates for twelve packages, and library features for
agent_egress_outbound, email_reply_writer_inbound, universal_input_inbound and
entity_basic_types.

## How it was found

Running one package's tests alone; then `cargo check -p <package>
--all-features --all-targets` for each of the 696 workspace packages against a
migrated database. Fourteen more failed the same way; all pass now.

## Prevention

None added in this PR: CI checks the workspace as a whole, where feature
unification hides these gaps. A per-package all-features check is too slow for
PR CI (several hours of compile across the workspace), so it stays a manual
sweep.

## Prior art

None found in postmortems/. The crate split PR (#10111) fixed three earlier
cases of the same class before it merged (team_agents_outbound,
email_service, crm_outbound).
