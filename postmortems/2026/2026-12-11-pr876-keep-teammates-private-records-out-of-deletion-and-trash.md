---
pr: 876
title: "fix(crm): keep teammates' private records out of a deletion and the Trash"
date: 2026-12-11
area: "crm"
crates:
  - "crm_core"
  - "crm_outbound"
  - "macro_db_client"
paths:
  - ".sqlx/query-025cd18af1036ca4a88886aded12d5a28db1138159e6a620bebfb5cfd5807abd.json"
  - ".sqlx/query-0da0eefdf1d86536cee5c7fce129bf16b130d2d2392f9552aadc8f8f9dc1adc6.json"
  - ".sqlx/query-10547478e8d3deea6a53d63ffe168598efcd16f771c7bc6e77ae806511f48c1d.json"
  - ".sqlx/query-10cfc841946c63a82d5dba9f972e3dc69c786f9a74015be48d4533c3f10c1a20.json"
  - ".sqlx/query-14e4e701e0b6d5c094f028d2c513e26d84f356b70348935db3a64645c78c12ae.json"
  - ".sqlx/query-27b18bf741fce6d729ad5a422fa3bafaf4ac0ab992e484739c78a69094bc639f.json"
  - ".sqlx/query-29c932948be0ae946e9e272862d7c9d2ddd906dd9f8a3acc7609920344e7ec07.json"
  - ".sqlx/query-2bf8f944da5cce9baa05184df02df7cd93c5a5c1af5128e39c825a49f17b0b6d.json"
  - ".sqlx/query-31d5b0d6199e3ba96a73afb6d99dc178adc36994ebe77fe74f16b33cfc687656.json"
  - ".sqlx/query-3cb0a10fc60020b45c141c1df65b122009b6210cd48eb28d421404c11759aa5f.json"
  - ".sqlx/query-40f6f489049cd623f303289db9e3187cdf482eb6f15fd563b312a5422985104e.json"
  - ".sqlx/query-482b65a4b3ea04ca7374362bcaf6a039a351a8e333cef226b09711495f537724.json"
  - ".sqlx/query-569583caff65766ac7d080b8f2285693ff94a0cdbcd3a52cb504d3f4ee261a7c.json"
  - ".sqlx/query-5763262a65c8c33ad12ed342fa86059cd6aed7060372792e20ebd1719ff8ddc0.json"
  - ".sqlx/query-82720883775b516c4979a5fa87af11fe747d278e03610822d3ba70403b7aa829.json"
  - ".sqlx/query-b005c030e1ca3b4198550b9516d4bac88f7f82916e5584403e4b2297116ba629.json"
  - ".sqlx/query-bbbab497cc64a05586d891b31c3b5e01a189567c48da9a0cddb6056de7b4f1bd.json"
  - ".sqlx/query-c5bb2cdd91a6354314e92b8db86acb901a454e25c55199e13f483b47f72e8b13.json"
  - ".sqlx/query-c935594f91edaeb9c25bb783e05883c25c7bfece435ad64d4efe20ff79667a5b.json"
  - ".sqlx/query-c9f644f65df30840aa8d34bc99c1c86de348f7cc7b9d06c553adcea5a7b3fecb.json"
  - ".sqlx/query-d894ec191f2a0b013481cec3e9cc5a092713ddb1d05f7da3e06dc6677410f611.json"
  - ".sqlx/query-de4706fa0e9d39c4262ff3f331c7b1b115fcc7030280c0eb0404879f10c8895d.json"
  - ".sqlx/query-e0742614444144867b1ed35f7a482126ff48de79c0d26edfc6ceb400e86aac0c.json"
  - ".sqlx/query-f1a2394ce9d907aecb37fe557c4651d4c9fa0edb4348094fee3158a0061b1c78.json"
  - ".sqlx/query-fdc8cb80ece693fbc03f658dd01e0b04c3f3d7573d495575bfa2e90108f92602.json"
  - "crates/databases/crm/core/src/mailbox_removal/deletion.rs"
  - "crates/databases/crm/core/src/mailbox_removal/service.rs"
  - "crates/databases/crm/core/src/mailbox_removal/test.rs"
  - "crates/databases/crm/outbound/src/companies_repo/email_policy/source_changes.rs"
  - "crates/databases/crm/outbound/src/companies_repo/mailbox_removal.rs"
  - "crates/databases/crm/outbound/src/companies_repo/mailbox_removal/deletion.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/mailbox_removal.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/record_deletion.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/visibility_change.rs"
  - "crates/databases/crm/outbound/src/companies_repo/visibility_change.rs"
  - "crates/macro_db/macro_db_client/migrations/20261211044839_crm_removed_record_owner.sql"
  - "crates/macro_db/macro_db_client/migrations/20261211044840_backfill_crm_removed_record_owner.sql"
  - "crates/macro_db/macro_db_client/migrations/20261211044841_index_crm_removed_record_owner.sql"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-11-pr876-keep-teammates-private-records-out-of-deletion-and-trash.md"
severity: internal
source: written
---

# fix(crm): keep teammates' private records out of a deletion and the Trash

[#876](https://github.com/macro-inc/macro-internal/pull/876).

## Symptom

Nobody has hit this yet, because private CRM records can't be authored yet. Once they can, deleting a company would delete people at it who are private to other members, without the deleter ever seeing them. A person under a teammate's private company could be deleted by naming them. And every admin would see another member's private records in the Trash, with their names, addresses and counts.

## Root cause

The deletion added in #809 took a company's people through the company id alone, and its named-person check read only the person's own visibility. Both skipped the rule every contact read applies: a person is visible only with their company, and private records belong to their owner. The Trash copies carried no owner, so the list, detail and restore paths could filter only by who made the removal, and admins saw every copy.

## Fix

A company's deletion takes only the people the deleter can read. People private to someone else are detached: they lose the company but keep their visibility, and they are left out of the preview, counts and Trash. The deletion is refused if another person without a company already holds one of their addresses, if two of them share one, or if there are more of them than the deletion cap. A named person is checked together with their company. Each Trash copy now stores its owner: the private record's owner, or the private company's owner for that company's people. The visibility change keeps that owner up to date. The Trash leaves out another current member's private copies everywhere: the list, the detail, the counts and a restore's answer. The only exception is whoever made the removal. A migration backfills owners for copies already in the Trash.

## How it was found

An independent review of the private-records rollout, before authoring was turned on.

## Prevention

`record_deletion.rs` adds tests in which a teammate's private person, a private company, an address collision and more hidden people than the cap are present. They cover the deletion, the Trash list and detail, conflicts, restore, the remover's view, a member's departure, and the backfill. `visibility_change.rs` checks that a private person's copy keeps its owner. Each test fails when its fix is undone; that was checked by mutation.

## Prior art

- [#809](https://github.com/macro-inc/macro-internal/pull/809) added record deletion into the Trash. None of its tests had a hidden private person present.
- [#740](https://github.com/macro-inc/macro-internal/pull/740) made a person's copy record their company's visibility and fail closed. The user_id column follows that pattern.
- [#575](https://github.com/macro-inc/macro-internal/pull/575) (also #529, #282) applies the same three-way check (a private record, a person of a private company, a private person) to every sibling query, with no admin exception.
- [#804](https://github.com/macro-inc/macro-internal/pull/804) and [#839](https://github.com/macro-inc/macro-internal/pull/839): a refusal or an "N hidden" count must not reveal a private record, and each write path needs its own test.
