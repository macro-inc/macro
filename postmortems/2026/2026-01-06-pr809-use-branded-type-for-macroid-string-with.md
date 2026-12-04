---
pr: 809
title: "fix(user): use branded type for Macroid string with validation"
date: 2026-01-06
area: "user"
crates: []
paths:
  - "js/app/packages/block-channel/component/AttachmentsModal.tsx"
  - "js/app/packages/block-channel/component/Compose.tsx"
  - "js/app/packages/block-channel/component/Message/MessageContainer.tsx"
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/Compose.tsx"
  - "js/app/packages/block-email/component/MessageContainer.tsx"
  - "js/app/packages/core/component/NotificationRenderer.tsx"
  - "js/app/packages/core/component/Properties/component/modal/shared/PropertyEntitySelector.tsx"
  - "js/app/packages/core/component/References.tsx"
  - "js/app/packages/core/user/displayName.ts"
  - "js/app/packages/core/user/index.ts"
  - "js/app/packages/core/user/macroId.ts"
  - "js/app/packages/core/user/util.ts"
  - "js/app/packages/macro-entity/src/components/EntityWithEverything.tsx"
  - "js/app/packages/notifications/notification-resolvers.ts"
severity: user-facing
source: backfilled
---

# fix(user): use branded type for Macroid string with validation

[#809](https://github.com/macro-inc/macro/pull/809), merged 2026-01-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`authentication_service` will silently fail when you pass it an invalid user_id. This is already fixed. But in general we should
be more careful about passing around arbitrary strings and claiming that they are valid user ids.

Maybe zod would be a better use case for this. But for now I think this is sufficient.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
