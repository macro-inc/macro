---
pr: 839
title: "fix(crm): let only an eligible owner make a company or person private"
date: 2026-12-11
area: "crm"
crates:
  - "crm_core"
  - "crm_inbound"
  - "crm_outbound"
  - "graphql_crm"
  - "complete_graph"
  - "backend_integration_tests"
  - "document_storage_service"
paths:
  - "crates/databases/crm/core/src/auth/test.rs"
  - "crates/databases/crm/core/src/companies_repo.rs"
  - "crates/databases/crm/core/src/company_domains.rs"
  - "crates/databases/crm/core/src/company_domains/test.rs"
  - "crates/databases/crm/core/src/contact_filing.rs"
  - "crates/databases/crm/core/src/crm_transfer/records.rs"
  - "crates/databases/crm/core/src/crm_transfer/test.rs"
  - "crates/databases/crm/core/src/model.rs"
  - "crates/databases/crm/core/src/record_visibility.rs"
  - "crates/databases/crm/core/src/service.rs"
  - "crates/databases/crm/core/src/service/test.rs"
  - "crates/databases/crm/inbound/src/axum_router.rs"
  - "crates/databases/crm/inbound/src/axum_router/file_unfiled_contacts.rs"
  - "crates/databases/crm/inbound/src/toolset.rs"
  - "crates/databases/crm/outbound/src/companies_repo.rs"
  - "crates/databases/crm/outbound/src/companies_repo/contact_filing.rs"
  - "crates/databases/crm/outbound/src/companies_repo/contact_update.rs"
  - "crates/databases/crm/outbound/src/companies_repo/email_privacy.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/contact_emails.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/contact_filing.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/contact_update.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/create_contact.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/email_policy/source_changes.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/email_privacy/linked_personal.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/import_team_deletion.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/personal_emails.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/visibility_change.rs"
  - "crates/databases/crm/outbound/src/companies_repo/visibility_change.rs"
  - "crates/databases/crm/outbound/src/record_visibility.rs"
  - "crates/graphql/complete_graph/src/schema/test/crm_record/archived_company/fakes.rs"
  - "crates/graphql/graphql_crm/src/mutations.rs"
  - "crates/graphql/graphql_crm/src/test.rs"
  - "crates/testing/backend_integration_tests/tests/crm/http/company_aliases.rs"
  - "crates/testing/backend_integration_tests/tests/crm/http/company_contacts.rs"
  - "crates/testing/backend_integration_tests/tests/crm/http/email_policy/preview.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "services/document_storage_service/src/server.rs"
  - "postmortems/2026/2026-12-11-pr839-let-only-an-eligible-owner-make-a-record-private.md"
severity: internal
source: written
---

# fix(crm): let only an eligible owner make a company or person private

[#839](https://github.com/macro-inc/macro-internal/pull/839).

## Symptom

Nobody has hit this yet, because private CRM records can't be authored yet. Three gaps would have opened with authoring:

- Moving a Team person under your own private company made them private with no check on who may do it. Any member, or an agent acting for them, could hide a person the team works on, with no claim to that person.
- Unfiled-contact filing passed no actor, so it skipped every private company domain. An owner's private people never filed under their own company.
- Creating a company, adding a domain, or adding a person at a teammate's private company's domain answered "this domain is kept private by another member". That told admins and teammates that a private record exists at that domain.

## Root cause

The private-records foundation added the Team-to-Private rules (`RecordVisibilityFacts::eligibility`) for a visibility switch that didn't exist yet. The parent move in `contact_update.rs` already turned people private as a side effect, but it was written before those rules and only advanced the visibility revision.

Filing was made private-aware with no actor at all, the safe choice while nobody could own a private person under a company. With an owner it needs the owner's view: their own private company, a Team company, never a teammate's. It also must never create a Team company from a private person's address.

The domain refusal was a separate error, `CompanyDomainPrivate`, chosen so the owner of an unrelated archived company wouldn't be told to restore it. Its wording disclosed what it guarded.

## Fix

- The record-visibility service makes the switch: a member's own signed-in session, the flag, facts reread under both team privacy locks, and eligibility.
- The parent move runs the same session, flag and eligibility checks, under the locks it already takes.
- Filing reads each private person as their owner would. A private person with no company to join stays unfiled and counts under a new skip.
- A teammate's private company answers as an archived company does, and `CompanyDomainPrivate` is removed.

## How it was found

The review of the private-records stage listed the parent move and filing as gates before visibility authoring opens. The domain wording came up while planning authoring, when private companies were about to become common.

## Prevention

- `moving_a_team_contact_under_a_private_company_advances_team_visibility_revision` fails on the old code: the move succeeds with no session and no eligibility.
- `a_private_person_files_where_their_owner_would` fails on the old code: the owner's private people stay unfiled.
- `a_private_domain_holder_answers_others_as_an_archived_company_does` (core) and `a_private_companys_domain_answers_as_an_archived_company_does` (HTTP, teammate, admin and team owner) fail on the old code: the answer says the domain is kept private.
- `visibility_change.rs` pins the switch itself: who may make it, what each refusal leaves unchanged, the revision, the Trash copies and the source events.

## Prior art

- [#636](https://github.com/macro-inc/macro-internal/pull/636) added the visibility revision to the parent move. It treated the move as a cache event, not an authoring route, which is how it escaped the authoring rules.
- [#282](https://github.com/macro-inc/macro-internal/pull/282) added `CompanyDomainPrivate` and filing's actorless private skip, both correct while nothing could be authored.
- [#804](https://github.com/macro-inc/macro-internal/pull/804) and [#575](https://github.com/macro-inc/macro-internal/pull/575): each private-record rule has to be found on every route that reaches it, not just the one it was written for.
- [#13983](https://github.com/macro-inc/macro/pull/13983) set the model for refusals that omit inaccessible items' names.
