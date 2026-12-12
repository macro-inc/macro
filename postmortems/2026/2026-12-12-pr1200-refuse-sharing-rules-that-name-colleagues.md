---
pr: 1200
title: "fix(crm): refuse sharing rules that name colleagues, in the picker and on the server"
date: 2026-12-12
area: "crm"
crates:
  - "apps/web"
  - "crm_core"
  - "crm_outbound"
paths:
  - "apps/web/src/features/crm/core/email-share-picker.ts"
  - "apps/web/src/features/crm/views/email-share-dialog.tsx"
  - "apps/web/tests/functional/crm-email-privacy.spec.ts"
  - "crates/databases/crm/core/src/email_correspondents.rs"
  - "crates/databases/crm/core/src/email_policy_api.rs"
  - "crates/databases/crm/core/src/service/email_policy_api.rs"
  - "crates/databases/crm/outbound/src/companies_repo/email_policy/targets.rs"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-12-pr1200-refuse-sharing-rules-that-name-colleagues.md"
severity: user-facing
source: written
---

# fix(crm): refuse sharing rules that name colleagues, in the picker and on the server

[#1200](https://github.com/macro-inc/macro-internal/pull/1200), opened 2026-12-12.

## Symptom

In selective email sharing, still behind its flag, **Choose what to share** accepted a typed or pasted address or domain at a teammate's mailbox domain and saved it as a rule. A colleague's address at the member's own domain went through too; only a whole domain at the mailbox's own domain was refused, and only in the picker. Through Edit JSON, the SDK or an agent, the server saved any such rule, listing an own-domain one as a warning.

## Root cause

- The picker's refusal knew the mailbox's own domain only, and for whole domains only. The correspondents read already knew every internal domain (#1177) but only the mail search used it.
- The server's rules check, `validate_targets`, had no notion of colleagues. It flagged a rule at the owner's address or domain as "broad" and saved it. Rules match every thread participant, colleagues included, so a rule naming colleagues shares every thread one of them is on.

## Fix

- `validate_targets` (validate, save and preview) refuses an address rule at or under the mailbox's or a team mailbox's company domain, and a domain rule at, under or above one. The team's mailbox domains reach it as `EmailRuleTargetFacts.mailbox_domains`, read by the existing mailbox domains query only for rule sets with address or domain rules. The internal set comes from `internal_domains`, the function the correspondents read uses, so the personal-provider exception lives in one place.
- The picker refuses the same entries inline from the read's `internal_domains`, waiting for the read while it loads. Colleagues never start ticked, saved rules included, so a saved rule that now names colleagues shows unticked with the existing "Stops sharing" note and the next save removes it. Ticking such a row says why without holding Save.

## How it was found

While fixing the picker's mail search in #1177, reading the typed-entry refusal next to it. An independent review of the first version of this fix then found that a first share could pre-tick a company covering a teammate's subdomain, and that a saved colleague rule would block every later save without saying why. Both are fixed here.

## Prevention

- `service/email_policy_api/test.rs` covers teammate domains, subdomains, a parent domain, the own company, a sibling domain sharing a suffix, and personal providers passing.
- `companies_repo/test/email_policy/targets.rs` asserts the read and locked rule facts carry a teammate's mailbox domain, and nothing for rule sets without address or domain rules. It fails if `read_targets` stops reading them.
- `crm-email-privacy.spec.ts` covers typed refusals with Save off, a first share leaving colleagues unticked with company and person ticks refused, and a saved colleague rule starting unticked and removed on save. Each failed before the change that made it pass.

## Prior art

- [#1177](https://github.com/macro-inc/macro-internal/pull/1177) `postmortems/2026/2026-12-12-pr1177-keep-focus-close-the-host-on-review-and-leave-colleagues-out.md`: the picker's mail search offered colleagues; the fix returned `internal_domains` from the correspondents read and filtered search results. It left typed entries and the server's rules check alone, which this change covers with the same function.
- [#11167](https://github.com/macro-inc/macro/pull/11167) `postmortems/2026/2026-11-18-pr11167-refuse-blocking-a-domain-that-hides-your-own.md`: refused a blocked domain that would hide the member's own mailbox, checked on the server with the scoped mailbox domains, while keeping removal of existing entries possible. This change applies the same server-side rule to sharing rules and keeps removal unchecked.
