---
pr: 913
title: "fix(crm): bring a restored private person back without a company a teammate made private"
date: 2026-12-11
area: "crm"
crates:
  - "crm_outbound"
paths:
  - "apps/docs/product/crm.mdx"
  - "crates/databases/crm/outbound/src/companies_repo/mailbox_removal.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/record_deletion.rs"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): bring a restored private person back without a company a teammate made private

[#913](https://github.com/macro-inc/macro-internal/pull/913).

## Symptom

A member deleted their private person from a Team company. A teammate then made that company private, which was allowed because the person was only in the Trash. When the first member restored the person, they came back under the company. The person was private to one member and the company to the other. Reading a contact needs access to both, so neither of them saw the person again.

## Root cause

Making a company private checks its live people for a teammate's private person, but not the Trash. The Trash restore put a person back under their company whatever that company's visibility had become. It updated only the copy's `parent_visibility` and owner. A private person could therefore end up under a company private to someone else, which no other path allows.

## Fix

When the restore puts a person back, it reads their company's visibility and owner. If the person is private, their owner is still a member, and the company is now private to someone else, the person comes back without a company and stays private to their owner. That is where #876's deletion leaves a teammate's private people when their company is deleted. The person's address can't collide with an unfiled holder, because the restore plan already leaves out a person whose address a live contact holds.

## How it was found

Read from the code while reviewing #876's deletion rule for private people. It was not reported from use.

## Prevention

`a_private_person_restored_after_a_teammate_made_their_company_private_comes_back_without_it` (`companies_repo/test/record_deletion.rs`) runs the whole sequence through the real deletion, visibility change and restore. It checks that the person comes back private to their owner, without a company, and that the owner can open them. With the fix reverted, the person lands back under the company.

## Prior art

- [#876](https://github.com/macro-inc/macro-internal/pull/876) made a company's deletion leave a teammate's private people there unfiled and still theirs. This restore follows the same rule.
- [#740](https://github.com/macro-inc/macro-internal/pull/740) kept a private company's person in the Trash while that company is gone, deciding from the snapshot and the company's state at restore time. This fix decides the same way.
- [#839](https://github.com/macro-inc/macro-internal/pull/839) added the make-private rule that a teammate's private person blocks it. That rule checks live people only, which is what let this state arise.
