---
pr: 1336
title: "fix(crm): merge people filed under different companies"
date: 2026-12-12
area: "crm"
crates:
  - "crm_core"
  - "crm_outbound"
  - "crm_inbound"
  - "agent_inmem_inbound"
  - "apps/web"
  - "packages/sdk"
paths:
  - ".sqlx/query-03871e6df048f8d0f6cf6e15ca6bdf8b76ed693184d6dbdbb1b62045bc7e6d42.json"
  - ".sqlx/query-dd82ec6f83606f29a80faf6f65901946b48f2bc4209ba8b9e932eb5097aa4dc3.json"
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/core/merge.ts"
  - "apps/web/src/features/crm/views/merge-dialog.test.tsx"
  - "apps/web/src/features/crm/views/merge-dialog.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/mergeBlock.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/mergePreview.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/otherCompanyPerson.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/zod.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/ai/sessions/agent_inmem/inbound/src/rig_engine/test/flag_off_typescript.json"
  - "crates/databases/crm/core/src/record_merge.rs"
  - "crates/databases/crm/core/src/record_merge/plan.rs"
  - "crates/databases/crm/core/src/record_merge/test.rs"
  - "crates/databases/crm/inbound/src/toolset/merge.rs"
  - "crates/databases/crm/outbound/src/companies_repo/contact_merge.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/record_merge.rs"
  - "crates/databases/crm/outbound/src/record_merge.rs"
  - "docs/agent-guide/crm.md"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
  - "packages/sdk/src/entities/crm-merges/merges.ts"
  - "postmortems/2026/2026-12-12-pr1336-merge-people-filed-under-different-companies.md"
severity: user-facing
source: written
---

# fix(crm): merge people filed under different companies

[#1336](https://github.com/macro-inc/macro-internal/pull/1336).

## Symptom

Merging two people who were filed under different companies was refused
whenever someone merged away held a work address or no address. The review
said to merge their companies first, which is wrong when the companies really
are different. Unlinking the person instead wasn't possible either, because a
person whose address is on their company's domain can't leave it.

## Root cause

When people merges came in (#12155), `different_companies_block` held a merge
to the rule for editing a person: a person merged away changes company, and an
edit lets only a personal-provider address change company. A merge is not an
edit, though. The merged person's addresses join the kept person as further
addresses. When nobody holds an address as their primary one under its
domain's company, email sync refreshes the one person holding it as a further
address instead of filing a new person, so lifting the rule files no
duplicate. The unsafe case is a work address that becomes the primary address
of a kept person filed under a company with a different domain. Sync files a
primary address under its domain's company whatever company the holder has,
so the merged person would come back.

## Fix

The kept person keeps their company and primary address, and anyone merged
from another company leaves it. The review lists them as "<name> leaves
<company>", using the review's told-apart names. The block now applies only
to a kept person under a company who would take, as their primary address, a
leaving person's work address on another domain than their company's. That
happens when they have none of their own, or when their primary address is
one sync finds that person by: a further address of theirs, or their primary
one on their company's domain. The merge state now reads each person's
company domains to tell, and generic-provider addresses, which sync never
files, don't count. Its copy says to keep one of those people instead. A kept person without a company is fine, because the
merge marks them manual and sync leaves a lone manual holder where it is.
Editing a person's company is unchanged.

## How it was found

A customer report: the same people, filed under different companies, couldn't
be merged.

## Prevention

`crm_core` unit tests pin the planner. Merging across companies is allowed,
and only the two primary-address cases are blocked, never for an address on
the kept person's own company's domain. A `crm_outbound` database
test merges people across companies and then syncs mail from the address that
moved: nobody new is filed under the other company. Another test refuses the
no-address case at commit and the shared-address case in the review, commits
the allowed alternatives, then syncs. The merge dialog test
renders the "leaves" line and still offers the merge.

## Prior art

- [#12155](https://github.com/macro-inc/macro/pull/12155) added people merges
  with this block, by parity with editing a person.
- [#13323](https://github.com/macro-inc/macro/pull/13323): review text names
  same-named records apart, so the "leaves" line uses those labels.
- [#804](https://github.com/macro-inc/macro-internal/pull/804): merge text must
  not name teammates' private records. A merge refuses another member's
  private company, so the companies it names are ones the admin can open.
