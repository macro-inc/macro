---
pr: 6939
title: "fix(email): email inbox selector"
date: 2026-09-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
  - "apps/web/src/features/email-compose/primitives/email-composer.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/tests/composer.ts"
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
  - "apps/web/src/features/email-view/components/EmailHeader.tsx"
  - "apps/web/src/features/email-view/components/EmailInboxSelector.tsx"
  - "apps/web/src/features/email-view/components/EmailSidebar.tsx"
  - "apps/web/src/features/email-view/compose-email.ts"
  - "apps/web/src/features/email-view/email-view-context.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/inbox-selection.test.ts"
  - "apps/web/src/features/email-view/inbox-selection.ts"
  - "apps/web/src/features/email-view/persistence.ts"
  - "apps/web/src/features/email-view/primitives/inbox-selection-reconciliation.test.ts"
  - "apps/web/src/features/email-view/primitives/inbox-selection-reconciliation.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(email): email inbox selector

[#6939](https://github.com/macro-inc/macro/pull/6939), merged 2026-09-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Makes the active email inbox clear and uses that inbox as the sender when starting a new email.

- Moves inbox selection above New email, marks the selected row with an accent check, and keeps Connect another account visible beneath the list. The list scrolls after roughly four rows without overscroll.
- Shows a borderless `from [address]` dropdown beside the view title for a selected account. All inboxes is a menu option; there is no clear button or address tooltip. The address stays 14px and `from` stays 12px across widths, aligned to the title baseline.
- With one connected account, shows only its selected address and hides the redundant inbox menus and All inboxes row.
- Normalizes saved multi-inbox selections to the first saved inbox; empty selections become All inboxes. Initial state and subsequent inbox changes use the same normalization. Once linked accounts load successfully, selections for removed accounts reset to All inboxes. Reconciliation runs once per email view, including on touch devices with the filter drawer closed.
- Captures split navigation during render so both New-email buttons open compose in their originating Email split, even when another split is active.
- Prefills new messages with the selected sender, uses the primary inbox for All inboxes, and preserves the sender on existing drafts.

Validation: `just check`, web TypeScript checking, 22 composer/persistence tests, and 46 inbox migration/reconciliation/query tests passed. Browser verification covered single- and multiple-inbox layouts and typography at 680px and 1400px. The single-inbox case used a temporary local fixture, removed after verification. Verified in the browser that a saved two-inbox selection restores one checked address and that All inboxes clears it; restored the original local preference afterward. Also verified stale-inbox recovery and both compact-header and wide-sidebar compose actions with Drive active in another split; closed the empty test composers. Verified with a temporary touch-mode override that a removed saved inbox is cleared and mail loads with the drawer closed and no picker mounted; removed the override and restored the original local preference. Updated the app agent guide with the final behavior.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/primitives/email-composer.test.ts`
- `apps/web/src/features/email-compose/tests/composer.ts`
- `apps/web/src/features/email-view/email-view-context.test.tsx`
- `apps/web/src/features/email-view/inbox-selection.test.ts`
- `apps/web/src/features/email-view/primitives/inbox-selection-reconciliation.test.ts`

## Prior art

_not recorded_
