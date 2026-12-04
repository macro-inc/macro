---
pr: 450
title: "Fix(comms): Use contacts as single source of truth"
date: 2025-12-08
area: "comms"
crates: []
paths:
  - "js/app/packages/app/component/QuickCreateMenu.tsx"
  - "js/app/packages/app/component/command/useCommandItems.ts"
  - "js/app/packages/block-channel/component/ParticipantManager.tsx"
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu.tsx"
  - "js/app/packages/core/component/Properties/component/modal/shared/PropertyEntitySelector.tsx"
  - "js/app/packages/core/internal/DataDebug.tsx"
  - "js/app/packages/core/signal/useCombinedRecipient.ts"
  - "js/app/packages/core/user/combinedRecipient.ts"
  - "js/app/packages/core/user/displayName.ts"
  - "js/app/packages/core/user/emailContacts.ts"
  - "js/app/packages/core/user/index.ts"
  - "js/app/packages/service-clients/service-auth/client.ts"
severity: user-facing
source: backfilled
---

# Fix(comms): Use contacts as single source of truth

[#450](https://github.com/macro-inc/macro/pull/450), merged 2025-12-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

We consolidate contacts from a couple of sources but we should be using a single source of truth. This PR removes usage of `useOrganizationUsers` (organizations are being replaced with teams anyway) and `useEmailContacts` in favor of just using `useContacts`.  With this we can also remove the combination and deduping of sources' items in `useCombinedRecipients` and just use `useContacts`. Switches to use `getUserNamesWithEmail` for `fetchDisplayNames`

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
