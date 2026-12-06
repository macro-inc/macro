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
source: enriched
---

# Fix(comms): Use contacts as single source of truth

[#450](https://github.com/macro-inc/macro/pull/450), merged 2025-12-08.

## Symptom

_not recorded_

## Root cause

Recipient and contact surfaces drew on both `useOrganizationUsers` and `useEmailContacts`, with `useCombinedRecipients` merging and deduplicating the sources.

## Fix

The command menu, participant picker, and recipient components switch to `useContacts`. The recipient picker can use that list directly, and `fetchDisplayNames` resolves names using `getUserNamesWithEmail`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#417](https://github.com/macro-inc/macro/pull/417): addressed duplicate people listings in mentions.
