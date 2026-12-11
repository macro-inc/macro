---
pr: 887
title: "fix(crm): keep mail only a hidden rule target shares away from members"
date: 2026-12-11
area: "crm"
crates:
  - "entity_access_outbound"
  - "email_outbound"
  - "macro_db_client"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/block-email/component/useEmailThreadTools.tsx"
  - "apps/web/src/features/crm/components/email-policy-rules.tsx"
  - "apps/web/src/features/crm/context/crm-context.tsx"
  - "apps/web/src/features/crm/core/email-policy.ts"
  - "apps/web/src/features/crm/core/email-privacy.test.ts"
  - "apps/web/src/features/crm/core/email-privacy.ts"
  - "apps/web/src/features/crm/core/mailbox-removal.ts"
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/crm/queries/company-emails.ts"
  - "apps/web/src/features/crm/queries/contact-emails.ts"
  - "apps/web/src/features/crm/queries/crm-email-lists.test.ts"
  - "apps/web/src/features/crm/queries/email-filter.ts"
  - "apps/web/src/features/crm/queries/email-policy.test.ts"
  - "apps/web/src/features/crm/queries/email-policy.ts"
  - "apps/web/src/features/crm/queries/email-privacy.test.ts"
  - "apps/web/src/features/crm/queries/email-privacy.ts"
  - "apps/web/src/features/crm/queries/mailbox-removal.test.ts"
  - "apps/web/src/features/crm/queries/mailbox-removal.ts"
  - "apps/web/src/features/crm/thread-exclusion-adapter.ts"
  - "apps/web/src/features/crm/views/email-policy-pages.tsx"
  - "apps/web/src/features/crm/views/email-privacy-mailboxes.tsx"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "apps/web/src/features/crm/views/shared/mailbox-removal.tsx"
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/src/lib/service-clients/service-storage/crm-email-policy.ts"
  - "apps/web/tests/functional/crm-email-privacy/fixture.tsx"
  - "apps/web/tests/functional/crm-multi-inbox.spec.ts"
  - "apps/web/tests/functional/crm-multi-inbox/fixture.tsx"
  - "apps/web/tests/functional/crm-multi-inbox/index.html"
  - "apps/web/tests/functional/vite.config.ts"
  - "crates/email/email/outbound/src/email_pg_repo/dynamic/query.rs"
  - "crates/email/email/outbound/src/email_pg_repo/dynamic/query/team_scope.rs"
  - "crates/email/email/outbound/src/email_pg_repo/dynamic/query/team_scope/test/selected.rs"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries/thread_access.rs"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries/thread_access/test.rs"
  - "crates/entities/access/entity_access/outbound/src/pg_access_repo/queries/thread_access/test/batch.rs"
  - "crates/macro_db/macro_db_client/migrations/20261211080132_crm_email_thread_allowed_reader_role.sql"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "docs/agent-guide/crm.md"
  - "packages/sdk-mcp/src/__snapshots__/kinds.snapshot.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
  - "packages/sdk/src/entities/crm-email-privacy/email-privacy.ts"
  - "packages/sdk/src/entities/crm-email-privacy/email-rule-preview.ts"
  - "packages/sdk/src/entities/crm-email-privacy/email-rule-revision.ts"
  - "packages/sdk/src/entities/crm-mailbox-removal/mailbox-removal.test.ts"
  - "packages/sdk/src/entities/crm-mailbox-removal/mailbox-removal.ts"
  - "packages/sdk/src/macro.ts"
  - "packages/sdk/tests/crm-email-privacy.test.ts"
  - "postmortems/2026/2026-12-11-pr887-keep-mail-only-a-hidden-rule-target-shares-away-from-members.md"
severity: user-facing
source: written
---

# fix(crm): keep mail only a hidden rule target shares away from members

[#887](https://github.com/macro-inc/macro-internal/pull/887).

## Symptom

On a team using selected email sharing, a plain member could open, and see in Team email lists, mail that reached the team only because an admin's mailbox, or a shared inbox with an admin delegate, had a rule naming a hidden company or person. Hidden records are otherwise admin-only.

## Root cause

`crm_email_thread_allowed` and the Team read's `selected_targets.sql` let a hidden target count when the mailbox side may see hidden records: the member owner's role, or `admin` for a shared inbox with a live admin delegate. Neither took the reader's role. The per-reader `hidden_veto` covers only addresses of hidden contacts, so an address at a hidden company's domain with no contact behind it went through for every reader.

## Fix

`crm_email_thread_allowed(team, thread, reader_role)` gives a reader who isn't an owner or admin the member answer for hidden targets. Direct thread access passes the requester's role. The optimized Team read folds the reader's role into its `contributing` role, and the general Team read passes it to the function. The two-argument form answers as an admin for callers with no reader (the interactions scan, previews, older binaries during the deploy).

## How it was found

Code review of the multi-inbox shared-inbox rules, which checked the mailbox side's admin delegate but not the reader. #272 dropped the member-reader assertions it couldn't yet satisfy.

## Prevention

Tests cover every read path (one thread, batch, explain, inline, optimized page, general page) with admin and member readers, and fail on main. `docs/CRM_EMAIL_PRIVACY.md` states that hidden rule targets depend on both the mailbox side and the reader.

## Prior art

- [#12509](https://github.com/macro-inc/macro/pull/12509) (`postmortems/2026/2026-12-01-pr12509-scope-batch-and-narrow-the-backend-crm-email-reads.md`): added `hidden_veto` so Team lists match thread access for hidden contacts; each access rule needs its restatement in the Team read.
- [#508](https://github.com/macro-inc/macro-internal/pull/508) (`postmortems/2026/2026-12-10-pr508-leave-own-domain-threads-out-of-a-teammates-team-email-lists.md`): the Team read restated only part of thread access; test each rule per reader role.
- [#798](https://github.com/macro-inc/macro-internal/pull/798) (`postmortems/2026/2026-12-10-pr798-hide-macro-sign-in-mail-from-team-crm-reads.md`): change `hidden_veto` and all three `thread_access.rs` statements together and test every reader through every path.
- [#495](https://github.com/macro-inc/macro-internal/pull/495) (`postmortems/2026/2026-12-10-pr495-stop-unsent-drafts-from-sharing-internal-threads-with-the-team.md`): the one-thread, batch and explain statements change together.
