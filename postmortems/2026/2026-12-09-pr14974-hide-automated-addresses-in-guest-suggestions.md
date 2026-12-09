---
pr: 14974
title: "fix(calendar): hide automated addresses in guest suggestions"
date: 2026-12-09
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/composer/EventGuestsEditor.test.tsx"
  - "apps/web/src/features/calendar/components/composer/EventGuestsEditor.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.test.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
  - "apps/web/src/features/property/editors/selectors/address-lookup.ts"
  - "apps/web/src/features/property/editors/selectors/entityUtils.test.ts"
  - "apps/web/src/features/property/editors/selectors/entityUtils.ts"
  - "apps/web/src/features/property/editors/selectors/types.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.tsx"
  - "apps/web/src/lib/core/context/quickAccess/person-list.test.tsx"
  - "apps/web/src/lib/core/context/quickAccess/person-list.ts"
  - "apps/web/src/lib/core/user/automated-address.test.ts"
  - "apps/web/src/lib/core/user/automated-address.ts"
  - "apps/web/src/lib/queries/contacts/recipient-window.ts"
severity: user-facing
source: written
---

# fix(calendar): hide automated addresses in guest suggestions

[#14974](https://github.com/macro-inc/macro/pull/14974).

## Symptom

Calendar guest pickers (event create and edit, invite guests, forward invitation, and AI calendar drafts) suggested automated mailboxes such as `noreply@` and `notifications@` during empty browse and partial search, unlike mail To/Cc/Bcc, share, and new DM pickers.

## Root cause

`EventGuestPicker` uses `PropertyEntitySelector`, which queried Quick Access in `property` mode (`useQuickAccessEntities`). `property` mode intentionally retains automated contacts for non-outbound pickers (such as filter menus and person properties) and applies neither the native `PeopleMode::Recipient` automated-address exclusion nor the JS `isAutomatedAddress` filter used by `createContactRecipientSource`.

## Fix

Extracted `isSuggestedAddress` in `automated-address.ts` and shared it across `recipient-window.ts`, Quick Access `person-list.ts` (for server fallbacks and in-flight keystrokes in `recipient` mode), and `PropertyEntitySelector` (`canSuggestUser`). Added an opt-in `hideAutomatedAddresses` flag on `EntitySelectorConfig` (set only by `EventGuestPicker`) that switches Quick Access to `peopleMode: 'recipient'` and hides unselected automated addresses until their full address is typed, while keeping already-selected automated guests visible and leaving other `property` pickers unchanged.

## How it was found

User report of automated senders appearing in calendar guest suggestions.

## Prevention

Added regression tests in `automated-address.test.ts`, `person-list.test.tsx`, `QuickAccessSource.test.ts`, `entityUtils.test.ts`, `PropertyEntitySelector.test.tsx`, and `EventGuestsEditor.test.tsx` verifying that automated contacts stay hidden on empty browse and partial queries, appear when typed in full, stay visible when already selected, and remain listed in ordinary `property` pickers.

## Prior art

- [#8799](https://github.com/macro-inc/macro/pull/8799) `postmortems/2026/2026-10-30-pr8799-commit-the-typed-recipient-and-hide-automated.md`: suppressed automated suggestions in `RecipientSelector`, leaving `PropertyEntitySelector`-backed calendar guest pickers unfiltered.
- [#10273](https://github.com/macro-inc/macro/pull/10273) `postmortems/2026/2026-11-11-pr10273-stop-rebuilding-the-people-list-on-every.md`: keep Quick Access people window setup untracked so reactive reads never rebuild the list on keystrokes or pages.
