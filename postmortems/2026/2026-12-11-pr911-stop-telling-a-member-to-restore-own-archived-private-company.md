---
pr: 911
title: "fix(crm): stop telling a member to restore their own archived private company"
date: 2026-12-11
area: "crm"
crates:
  - "crm_inbound"
  - "graphql_crm"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/views/add-pipeline-record.test.tsx"
  - "apps/web/src/features/crm/views/add-pipeline-record.tsx"
  - "apps/web/src/features/crm/views/contact-creation-error.ts"
  - "apps/web/src/features/crm/views/create-contact.tsx"
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-errors.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-errors.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-crm-create.ts"
  - "crates/databases/crm/inbound/src/axum_router.rs"
  - "crates/databases/crm/inbound/src/toolset.rs"
  - "crates/databases/crm/inbound/src/toolset/company_domains.rs"
  - "crates/databases/crm/inbound/src/toolset/test.rs"
  - "crates/graphql/graphql_crm/src/mutations.rs"
  - "crates/graphql/graphql_crm/src/test.rs"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): stop telling a member to restore their own archived private company

[#911](https://github.com/macro-inc/macro-internal/pull/911).

## Symptom

A member who created a person with an email at their own private company's domain, while that company was archived, was told "crm company is archived; restore it before making this change" by the API and the AI tools. They can't restore it: restoring needs the admin or owner role, and no other admin sees a member's private company. **New contact** showed "A contact with this email already exists." for the same refusal. The AI tool's error said only "CRM request failed", and **AddCompanyDomain**'s description promised to name the company holding a domain even when the caller can't see it.

## Root cause

The archived-company refusal (`CrmError::CompanyHidden`) had one sentence, written when only admins could reach it. Contact creation by domain sends it to the private company's owner, whatever their role. The web create helper kept only the GraphQL error code, CONFLICT, which the dialog read as a taken address. The AI toolset had no wording for the refusal. The tool description predates the withheld-holder wording of #878.

## Fix

The GraphQL refusal says the company is archived and the change can't be made, with no instruction to restore, and sets a `companyArchived` extension, and the web create helper reads it as its own code, `COMPANY_ARCHIVED`. **New contact** and a pipeline's **Add contact** say "Their company is archived. Restore it first." to an admin and "Their company is archived." to a member. The REST refusal and the AI tool's error share one message that states who can restore an archived company, including that only the owner can restore a private one. **AddCompanyDomain** says the error names the holder only when the caller can see it.

## How it was found

Review of #894, which reworded the domain refusals and left this one out because it still reached a member at their own archived private company's domain.

## Prevention

`toolset/test.rs` checks the REST answer is a CONFLICT that names the private owner rule and matches the AI tool's error. `graphql_crm` checks the GraphQL message promises no restore and carries `companyArchived`. `crm-errors.test.ts` checks the extension becomes its own code, and `add-pipeline-record.test.tsx` checks only an admin is told to restore.

## Prior art

- [#894](https://github.com/macro-inc/macro-internal/pull/894) stopped domain refusals promising a restore or a removal the caller can't make, and named this refusal as still open.
- [#878](https://github.com/macro-inc/macro-internal/pull/878) worded a withheld domain holder as a company the caller can't see, because an admin can't restore a private company either.
- [#876](https://github.com/macro-inc/macro-internal/pull/876) kept teammates' private records out of deletions, the rule that no admin sees another member's private record.
