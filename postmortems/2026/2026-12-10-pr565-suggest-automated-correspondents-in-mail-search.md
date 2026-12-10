---
pr: 565
title: "fix(email): suggest automated and received correspondents after from: and to:"
date: 2026-12-10
area: "email"
crates:
  - "agent_attribution"
  - "document_storage_service"
  - "opensearch_types"
  - "opensearch_client"
  - "email_db_client"
  - "search_types"
  - "search_service_core"
  - "search_service_outbound"
  - "search_service_inbound"
  - "@coparse/web"
  - "@macro-inc/sdk"
paths:
  - ".sqlx/query-533631607e3f7cfccfec5c163f787a0d14ddf3a4e3e49ce74a3ea398393a39cc.json"
  - ".sqlx/query-c9384416a4f70fa3caa551d316a78bd3e29d41bb7b587770ca8bc49412b8387e.json"
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/email-view/queries/use-email-search-values.test.ts"
  - "apps/web/src/features/email-view/queries/use-email-search-values.ts"
  - "apps/web/src/features/routines/queries/routine-draft.test.ts"
  - "apps/web/src/lib/queries/auth/account-scope.ts"
  - "apps/web/src/lib/queries/email/correspondents.ts"
  - "apps/web/src/lib/queries/email/keys.ts"
  - "apps/web/src/lib/service-clients/service-search/client.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/emailCorrespondentOperator.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/emailCorrespondentSuggestion.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/emailCorrespondentSuggestionName.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/emailCorrespondentSuggestionsRequest.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/emailCorrespondentSuggestionsRequestLimit.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/emailCorrespondentSuggestionsResponse.ts"
  - "apps/web/src/lib/service-clients/service-search/generated/models/index.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "crates/clients/vendors/opensearch_client/src/email.rs"
  - "crates/clients/vendors/opensearch_client/src/error.rs"
  - "crates/clients/vendors/opensearch_client/src/search/email_correspondents.rs"
  - "crates/clients/vendors/opensearch_client/src/search/email_correspondents/test.rs"
  - "crates/clients/vendors/opensearch_client/src/search/mod.rs"
  - "crates/email/email_db_client/src/contacts/get.rs"
  - "crates/email/email_db_client/src/contacts/get/test.rs"
  - "crates/search/search_service/core/AGENTS.md"
  - "crates/search/search_service/core/src/adapters.rs"
  - "crates/search/search_service/core/src/email_correspondents.rs"
  - "crates/search/search_service/core/src/email_correspondents/test.rs"
  - "crates/search/search_service/core/src/lib.rs"
  - "crates/search/search_service/inbound/src/api/context.rs"
  - "crates/search/search_service/inbound/src/api/search.rs"
  - "crates/search/search_service/inbound/src/api/search/email_correspondents.rs"
  - "crates/search/search_service/inbound/src/api/search/email_correspondents/test.rs"
  - "crates/search/search_service/inbound/src/api/search/simple.rs"
  - "crates/search/search_service/inbound/src/api/search/simple/simple_unified/test.rs"
  - "crates/search/search_service/inbound/src/api/swagger.rs"
  - "crates/search/search_service/outbound/AGENTS.md"
  - "crates/search/search_service/outbound/src/adapters.rs"
  - "crates/search/search_service/outbound/src/email_correspondents.rs"
  - "crates/search/search_service/outbound/src/lib.rs"
  - "crates/search/search_types/src/email.rs"
  - "crates/types/models/agent_attribution/src/scope.rs"
  - "crates/types/models/opensearch_types/src/search/emails.rs"
  - "docs/agent-guide/email.md"
  - "packages/code-mode-sdk/scripts/generate.ts"
  - "packages/sdk/generated/search/index.ts"
  - "packages/sdk/generated/search/sdk.gen.ts"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/specs/search.json"
  - "packages/sdk/src/coverage/skipped.ts"
  - "postmortems/2026/2026-12-10-pr565-suggest-automated-correspondents-in-mail-search.md"
  - "services/document_storage_service/src/rpc/search.rs"
severity: user-facing
source: written
---

# fix(email): suggest automated and received correspondents after from: and to:

[#565](https://github.com/macro-inc/macro-internal/pull/565).

## Symptom

Typing `from:` or `to:` in Mail search never suggested automated or one-way received senders such as `receipts@example.com`, `updates@example.com`, `support@example.com`, or `noreply@example.com`, whether typed by address prefix, domain, or display name.

## Root cause

`createEmailSearchPeople` (`apps/web/src/features/email-view/queries/use-email-search-values.ts`) passed `excludeAutomated: false` to `useEmailRecipientSource`, which only reads the local people cache mirrored from `user.contacts`. Email contact producers skip `email_utils::is_generic_email` addresses (`sync_contacts.rs`, `upsert_message.rs`, `fetch_contacts_emails_by_link_id`) and only promote sent recipients and address-book contacts into `user.contacts`, so automated and received-only correspondents never entered the local directory that `excludeAutomated: false` queried.

## Fix

Added a bounded `POST /search/email/correspondents` endpoint in `search_service` that aggregates matching sender or recipient addresses from the caller's readable non-deleting inboxes in the OpenSearch `emails` index (`size: 0`, `execution_hint: "map"` `doc_values` `terms` + `max(sent_at_millis)`, `terminate_after` `5000`/`2500`, `timeout: "1500ms"`, `cancel_after_time_interval=2s`, and a 3-character minimum query gate) and resolves normalized display names from `email_contacts` through a `LATERAL ... OFFSET 0` lookup on `idx_email_contacts_link_id_lower_email`. Wired `useEmailSearchCorrespondents` (`150ms` debounce, 3-character minimum, immediate `AbortController` abort on the next keystroke) into `createEmailSearchPeople` for `from:` and `to:` queries only, merging mail correspondents ahead of local directory results without modifying `user.contacts`, the local people cache, or composer recipient pickers.

## How it was found

Manual verification of Mail search people ranking after `#250` landed on dev.

## Prevention

Added OpenSearch request/response unit tests in `opensearch_client`, a cross-link `#[sqlx::test]` on `fetch_contact_names_by_link_ids_and_emails` in `email_db_client`, authorization/ranking and span-privacy tests in `search_service_core` and `search_service_inbound`, and Vitest unit tests in `use-email-search-values.test.ts` covering `from:`/`to:` merging, plain-word isolation, debouncing, and immediate abort on keystroke.

## Prior art

- [#250](https://github.com/macro-inc/macro-internal/pull/250) (`postmortems/2026/2026-12-08-pr250-rank-composer-recipients-by-frecency-and-local-part.md`): passed `excludeAutomated: false` in `use-email-search-values.ts` over a source that only read `user.contacts`.
- [macro-inc/macro#11710](https://github.com/macro-inc/macro/pull/11710): filtered `email_utils::is_generic_email` addresses out of email contact producers so automated addresses stayed out of `user.contacts`.
- [#238](https://github.com/macro-inc/macro-internal/pull/238) (`postmortems/2026/2026-12-09-pr238-hide-automated-addresses-in-guest-suggestions.md`): shared `isSuggestedAddress` across outbound recipient pickers while non-recipient modes still depended on `user.contacts` membership.
- [#363](https://github.com/macro-inc/macro-internal/pull/363) (`postmortems/2026/2026-12-09-pr363-hide-noreply-subdomains-from-people-suggestions.md`): aligned `noreply` subdomain filtering across Rust and TypeScript without covering service prefixes like `receipts@`, `updates@`, or `support@`.
- [macro-inc/macro#7058](https://github.com/macro-inc/macro/pull/7058) (`postmortems/2026/2026-09-26-pr7058-stop-pinning-one-person-s-name-onto-every-email.md`): normalized `email_contacts.name` through `email_utils::normalize_contact_name` so shared automated senders drop person-specific `"via ..."` names.
