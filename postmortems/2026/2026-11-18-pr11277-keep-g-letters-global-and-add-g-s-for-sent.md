---
pr: 11277
title: "fix(hotkeys): keep g letters global and add g s for Sent"
date: 2026-11-18
area: "hotkeys"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/app-sidebar/go-to-leader.ts"
  - "apps/web/src/components/app/app-sidebar/sidebar-links.test.ts"
  - "apps/web/src/components/app/app-sidebar/sidebar.tsx"
  - "apps/web/src/features/command/useCommandItems.ts"
  - "apps/web/src/features/email-view/email-route.ts"
  - "apps/web/src/features/email-view/use-email-view-hotkeys.test.tsx"
  - "apps/web/src/features/email-view/use-email-view-hotkeys.ts"
  - "apps/web/src/features/settings/Shortcuts.tsx"
  - "apps/web/src/lib/core/hotkey/tokens.ts"
  - "apps/web/tests/email-e2e/ledger/derive.ts"
  - "apps/web/tests/email-e2e/ledger/manifest/list.ts"
  - "apps/web/tests/email-e2e/ledger/proofs.tsv"
  - "apps/web/tests/email-e2e/ways-list2-tabs.spec.ts"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(hotkeys): keep g letters global and add g s for Sent

[#11277](https://github.com/macro-inc/macro/pull/11277), merged 2026-11-18.

## Symptom

The same go-to shortcut could navigate differently while Email was focused. There was no global shortcut for Sent.

## Root cause

The Email view registered higher-priority letters in the same go-to scope as the app shortcuts.

## Fix

Remove Email's conflicting letters and add global links for Signal and Sent with explicit search state. Skip resuming the previous view location when a shortcut names a destination tab.

## How it was found

_not recorded_

## Prevention

Update `sidebar-links.test.ts` and `apps/web/tests/email-e2e/ways-list2-tabs.spec.ts`.

## Prior art

None found.
