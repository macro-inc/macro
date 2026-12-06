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
source: enriched
---

# fix(user): use branded type for Macroid string with validation

[#809](https://github.com/macro-inc/macro/pull/809), merged 2026-01-06.

## Symptom

The authentication service had silently failed on invalid user IDs. The PR body says that service behavior had already been fixed.

## Root cause

Frontend callers could pass unvalidated strings to `useDisplayName` in `core/user/displayName.ts`.

## Fix

Require a branded `MacroId` for display-name lookups. Convert IDs through `tryMacroId` at call sites such as channel attachments, composers, and notifications before calling the hook.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
