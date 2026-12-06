---
pr: 6010
title: "fix(email): show share-menu emails in referencium"
date: 2026-08-28
area: "email"
crates:
  - "channels"
  - "web"
paths:
  - ".sqlx/query-17b62498d6b51217c7d86088a9be84dcca913396bfed619579b89879690c0cc4.json"
  - ".sqlx/query-2346ae595fc3c16fcd0cbc00d93f363ed3fdb0159871827c63d7e7e4a4e35ef5.json"
  - ".sqlx/query-83738f54a7c60ab63b5a34bbe91fbc9d5a6ae437ae40ce93363db4b96c0ff314.json"
  - "apps/web/src/lib/core/component/ForwardToChannel.tsx"
  - "apps/web/src/lib/service-clients/service-storage/client.ts"
  - "apps/web/src/lib/service-clients/service-storage/itemType.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/itemType.ts"
  - "crates/channels/src/domain/models.rs"
  - "crates/channels/src/domain/models/test.rs"
  - "crates/channels/src/domain/service/test.rs"
  - "crates/channels/src/outbound/pg_channels_repo.rs"
  - "crates/channels/src/outbound/pg_channels_repo/tests.rs"
severity: user-facing
source: enriched
---

# fix(email): show share-menu emails in referencium

[#6010](https://github.com/macro-inc/macro/pull/6010), merged 2026-08-28.

## Symptom

Sharing an email into a channel from the share menu did not show that channel in the
email's References panel.

## Root cause

`ForwardToChannel` wrote the attachment type as `email`, while mentions and reference
lookups used `thread`.

## Fix

`apps/web/src/lib/core/component/ForwardToChannel.tsx` uses
`itemTypeToReferenceEntityType` to write the canonical thread type.
`crates/channels/src/domain/models.rs` accepts both legacy spellings, and
`pg_channels_repo.rs` queries all three and normalizes stored attachments.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/service-clients/service-storage/itemType.test.ts` checks frontend
normalization. The channel model, service, and repository tests in
`crates/channels/src/domain/models/test.rs`, `src/domain/service/test.rs`, and
`src/outbound/pg_channels_repo/tests.rs` cover aliases, sharing, and reference lookups.

## Prior art

None found.
