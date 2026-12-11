---
pr: 884
title: "fix(crm): only the person can delete CRM companies and people"
date: 2026-12-11
area: "crm"
crates:
  - "crm_inbound"
  - "crm_core"
  - "graphql_crm"
  - "document_storage_service"
paths:
  - "crates/databases/crm/inbound/src/mailbox_removal.rs"
  - "crates/databases/crm/inbound/src/axum_extractors.rs"
  - "crates/graphql/graphql_crm/src/mutations.rs"
  - "services/document_storage_service/src/api/graphql_soup.rs"
  - "packages/sdk/src/entities/crm-mailbox-removal/mailbox-removal.ts"
severity: internal
source: written
---

# fix(crm): only the person can delete CRM companies and people

[#884](https://github.com/macro-inc/macro-internal/pull/884).

## Symptom

During a dev walk, a person asked Macro AI to delete a CRM person for good. The agent handed the job to a subagent, which deleted the record straight away: it showed no counts and asked nothing. The agent then told the person to delete the record from the CRM Trash in the app, which has no such action. The deletion endpoints weren't in a production release yet.

## Root cause

`POST /crm/record-deletions` served any caller holding the person's team access, programs included. The only thing between an agent and a deletion was the SDK's agent notes: "show the counts, call `deleteRecords` only after they confirm". Prose like that guides one agent's turn; it isn't enforced. A subagent doesn't inherit it, and a prompt can talk an agent past it. The same notes said pipeline entries "go when the Trash deletes them for good". That reads as an action someone takes, so the agent invented a Trash delete.

## Fix

The route refuses anything CRM's `by_program` counts with 403 `confirmation_required`, as record visibility does. That covers an agent, a routine, a code-mode request, an API key or MCP token, and an internal caller. GraphQL `deleteCrmRecords` gives the same answer unless the storage service marks the request as the person's own session: its GraphQL gate counts only agent, routine and artifact claims, code-mode requests and manager keys as programs. The SDK method is `@agent-exclude` and `@mcp-exclude`, so agents' programs and the MCP tools no longer offer it. The agent notes say a program can't delete records and that the Trash only shows and restores, deleting its contents automatically after 30 days.

## How it was found

Found in the dev walk of permanent deletion.

## Prevention

`only_the_persons_own_session_deletes_records` in `crates/databases/crm/inbound/src/mailbox_removal/test.rs` sends the delete as an agent token, an API token, a code-mode request and an internal service, and expects 403 `confirmation_required` with nothing deleted. It then sends it as the person's session and expects the deletion. Without the refusal it fails with 200 for the agent. `only_the_persons_own_session_may_delete_records` in `crates/graphql/graphql_crm/src/mutations/test.rs` runs the GraphQL mutation with and without the session marker; without the gate the unmarked request reaches the delete.

## Prior art

- [#864](https://github.com/macro-inc/macro-internal/pull/864): record visibility refuses programs on the server and excludes the SDK setter from agents and MCP; this follows it.
- [#10586](https://github.com/macro-inc/macro/pull/10586): agent programs could answer or approve their own requests; a confirmation has to be the person's act, enforced on the server, not asked for in a prompt.
- [#684](https://github.com/macro-inc/macro-internal/pull/684), [#685](https://github.com/macro-inc/macro-internal/pull/685), [#688](https://github.com/macro-inc/macro-internal/pull/688): person-only guards built on "not a program" let account-manager keys and other credential kinds through. `by_program` passes only the person's own session, so it covers them.
- [#10941](https://github.com/macro-inc/macro/pull/10941): routine tokens passed person-only routes; routines are refused here too.
