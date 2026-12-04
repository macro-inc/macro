---
pr: 8818
title: "fix(channels): show shared pull requests instead of no access"
date: 2026-10-26
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pr/component/PullRequestAttachment.test.tsx"
  - "apps/web/src/features/block-pr/component/PullRequestAttachment.tsx"
  - "apps/web/src/features/channel/Message/Attachments.test.tsx"
  - "apps/web/src/features/channel/Message/Attachments.tsx"
  - "apps/web/src/lib/service-clients/service-storage/itemType.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/itemType.ts"
severity: user-facing
source: backfilled
---

# fix(channels): show shared pull requests instead of no access

[#8818](https://github.com/macro-inc/macro/pull/8818), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

Sharing a pull request into a channel attaches the foreign-entity record. The message renders that attachment with the generic item preview, which has no read for foreign entities, so the pill says "No Access". Mentioning the same pull request loads the record and shows its title.

## Fix

Share still sends `{ entity_type: foreign_entity, entity_id }`. The message attachment row now treats `foreign` and `foreign_entity` as a pull request and renders the mention face: title, `#N`, status icon, and hover card.

```
share button → message attachment (foreign_entity)
                 └─ PullRequestAttachment → same face as @mention
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-pr/component/PullRequestAttachment.test.tsx`
- `apps/web/src/features/channel/Message/Attachments.test.tsx`
- `apps/web/src/lib/service-clients/service-storage/itemType.test.ts`

## Prior art

_not recorded_
