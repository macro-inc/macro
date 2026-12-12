---
pr: 1166
title: "fix(crm): keep open People lists from reloading when a company is archived, deleted or made private"
date: 2026-12-12
area: "crm"
crates:
  - "web"
  - "docs"
  - "crm_core"
  - "crm_outbound"
  - "soup_realtime_outbound"
  - "complete_graph"
  - "backend_integration_tests"
paths:
  - ".sqlx/query-218e5172026056ab6975a59595a1ae282a2392321616630ec12847c74fe20870.json"
  - ".sqlx/query-4079570990ad18c908fb13b480b7755ae2f2f183c7d28df8439bd906a4a112f3.json"
  - ".sqlx/query-446221cfb54759d8590ffda1e70127c551f1ab7e941ce9e8ece27083699207a2.json"
  - ".sqlx/query-86363416df194617bebed235519924784f7a9dc1abda03669bfffcb3760461c1.json"
  - ".sqlx/query-ae0eefe85c882a01acf072a2131ff86d4deb059fc5c620f33a3d460ae48968b7.json"
  - ".sqlx/query-c9f644f65df30840aa8d34bc99c1c86de348f7cc7b9d06c553adcea5a7b3fecb.json"
  - ".sqlx/query-e774409d9d2d4ea491efc95564fd5b1d8ea5ca0dc74555bfc9e02c4e69ba377f.json"
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/queries/remote-edits.ts"
  - "apps/web/src/lib/queries/soup/graphql/crm-record-revalidation.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/crm-record-revalidation.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "crates/databases/crm/core/src/companies_repo.rs"
  - "crates/databases/crm/core/src/mailbox_removal/deletion.rs"
  - "crates/databases/crm/core/src/mailbox_removal/service.rs"
  - "crates/databases/crm/core/src/mailbox_removal/test.rs"
  - "crates/databases/crm/core/src/record_changes.rs"
  - "crates/databases/crm/core/src/service.rs"
  - "crates/databases/crm/core/src/service/test.rs"
  - "crates/databases/crm/outbound/src/companies_repo.rs"
  - "crates/databases/crm/outbound/src/companies_repo/mailbox_removal/deletion.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/record_deletion.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/set_company_hidden.rs"
  - "crates/graphql/complete_graph/src/schema/test/crm_record/archived_company/fakes.rs"
  - "crates/search/soup/soup_realtime/AGENTS.md"
  - "crates/search/soup/soup_realtime/outbound/src/crm_records.rs"
  - "crates/search/soup/soup_realtime/outbound/src/crm_records/test.rs"
  - "crates/testing/backend_integration_tests/tests/crm/http/email_privacy/mailbox_domains.rs"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-12-pr1166-keep-open-people-lists-from-reloading-when-a-company-is-archived-deleted-or-made-private.md"
severity: user-facing
source: written
---

# fix(crm): keep open People lists from reloading when a company is archived, deleted or made private

[#1166](https://github.com/macro-inc/macro-internal/pull/1166).

## Symptom

A teammate with a People list open saw it reload in the background whenever someone on their team archived a company, deleted one, or made one private. After a company of more than 50 people was restored, its people came back only on the list's next read.

## Root cause

A company's archive or restore told its people one by one only up to 50 of them (#553), and a larger company was sent as the company alone. A deletion told the people it detached under the same cap, and never told the people it took with the company. To cover the people the server left out, the web client read every open People list again on any company archive or deletion, though the cache already holds those lists. The reload also covered another member's private person at an archived company, whom the server never told.

## Fix

The archive's write returns the people it changes. Team people go through the visibility path (#968): the company's viewers before the archive stand for theirs, so one viewer read covers them all, and every person is sent in batches of 200. Each private person at the company, the actor's or another member's, goes to their owner alone, on archive and on restore. A deletion tells each company with its Team people the same way, the named people and the deleter's own private people as themselves, and every person it detached. A Team person archived on their own at a company that wasn't archived is left out, so their id never reaches plain members; admins' lists drop them at the next sync. With every person patched, the web client no longer reads open People lists again.

## How it was found

While building the private-records visibility change (#968), whose path tells every person with no cap. An independent review of the first version found that it sent plain members the ids of private people and of people archived on their own, and missed another member's private people; the second commit fixes both.

## Prevention

- A service test checks that an archive reads the company's viewers once and tells a private person to their owner alone; another archives and restores a company of 281 people.
- A repository test checks the people an archive and a restore reach: a Team person, one archived on their own, the actor's private person and another member's.
- A repository test checks which people each deleted company reports, with one archived on their own.
- A notifier test sends 450 people and checks they go in batches of 200, 200 and 50.
- The mailbox-removal test detaches 251 people and checks each is told, and that the deleter's private person goes to the deleter alone.

## Prior art

- [#553](https://github.com/macro-inc/macro-internal/pull/553): added archive and restore realtime with the 50-person cap and the People-list reload that this removes.
- [#968](https://github.com/macro-inc/macro-internal/pull/968): a company's visibility change tells all its Team people, with the company's viewers standing for theirs and private people left out. Archive and deletion now take the same path.
- [#876](https://github.com/macro-inc/macro-internal/pull/876): the deletion that detaches a company's people, which told them under the same cap.
- [#529](https://github.com/macro-inc/macro-internal/pull/529) and [#591](https://github.com/macro-inc/macro-internal/pull/591): the record readers that keep an open person and a company's Team tab current. They are unchanged.
- [#13038](https://github.com/macro-inc/macro/pull/13038): Soup realtime removes each document or project from the people who lose it, one patch per record.
