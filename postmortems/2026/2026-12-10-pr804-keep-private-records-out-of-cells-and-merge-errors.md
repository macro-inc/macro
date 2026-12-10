---
pr: 804
title: "fix(crm): keep a teammate's private records out of cells and merge errors"
date: 2026-12-10
area: "crm"
crates:
  - "databases_core"
  - "databases_outbound"
  - "crm_outbound"
paths:
  - "crates/databases/crm/outbound/src/companies_repo/merge.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/record_merge.rs"
  - "crates/databases/databases/core/src/journal.rs"
  - "crates/databases/databases/core/src/journal/guard.rs"
  - "crates/databases/databases/core/src/ports.rs"
  - "crates/databases/databases/core/src/service/ops.rs"
  - "crates/databases/databases/core/src/service/ops/crm_references.rs"
  - "crates/databases/databases/core/src/service/test.rs"
  - "crates/databases/databases/core/src/service/test/crm_references.rs"
  - "crates/databases/databases/core/src/service/test/fakes.rs"
  - "crates/databases/databases/outbound/src/pg_databases_repo/test.rs"
  - "crates/databases/databases/outbound/src/pg_databases_repo/test/crm_references.rs"
  - "crates/databases/databases/outbound/src/pg_definition_store.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "postmortems/2026/2026-12-10-pr804-keep-private-records-out-of-cells-and-merge-errors.md"
severity: internal
source: written
---

# fix(crm): keep a teammate's private records out of cells and merge errors

[#804](https://github.com/macro-inc/macro-internal/pull/804).

## Symptom

Nobody has hit this yet, because private CRM records can't be authored yet. Once they can, a member could link a teammate's private company, or a person under it, from a database or pipeline row by its id. This works through the ops API, SQL writes, webhooks, forms or agent tools. Refusing a company merge would also tell an admin that a teammate keeps a conflicting contact private.

## Root cause

The private-records stage put the reference check in the properties service, where entity properties write. Database and pipeline cells don't write through properties: they go through the databases domain's own planner, `prepare_storage_batch`, and the properties service refuses database rows. So no cell write ran the check.

The merge refusal was written as an explanation for whoever hit it, and named the teammate and the private contact.

## Fix

`prepare_storage_batch` now collects the Company and Contact references each op's cells add. It asks the column-definition store, through the properties domain's `has_invisible_private_crm_reference`, whether any of them is hidden from the writer, and refuses the op if so. "Adds" has the same meaning as for properties: inserted rows count every reference, and updated cells count only what the cell did not hold already. Undo batches are exempt because they put back what cells held, and `Restoration` now marks them.

The merge refusal now reads "contacts under these companies share an address". It matches the refusal for adding an address a teammate's private contact holds.

## How it was found

The review of the private-records stage listed both as gates before visibility authoring opens.

## Prevention

- `a_new_row_may_not_reference_a_crm_record_the_writer_cannot_see` and `a_cell_keeps_a_hidden_reference_it_already_held` (databases core, fakes) fail on the old code: the hidden references are written.
- `a_row_may_not_reference_a_teammates_private_company_or_its_people` (databases outbound, Postgres, the service as hosts build it) fails on the old code too.
- `an_undo_puts_back_a_hidden_reference_the_change_removed` fails if the check runs on undo batches.
- The merge test asserts the refusal names neither "private" nor "teammate".

## Prior art

- [#575](https://github.com/macro-inc/macro-internal/pull/575) is the same pattern on webhooks: private visibility was added query by query and sibling queries were missed. Every path that reaches a record needs the check.
- [#611](https://github.com/macro-inc/macro-internal/pull/611) found that pipeline and database surfaces share one write path, so the check belongs in the shared layer, not in each surface.
- [#13983](https://github.com/macro-inc/macro/pull/13983) enforced definition access for property reads but missed value writes and bulk paths. Its fix also omitted inaccessible items' names, which is the model for the merge message.
- [#740](https://github.com/macro-inc/macro-internal/pull/740): a person under a private company is private through the company, which is why the check covers people of private companies too.
