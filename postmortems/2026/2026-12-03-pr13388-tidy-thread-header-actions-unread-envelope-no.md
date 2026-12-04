---
pr: 13388
title: "fix(email): tidy thread header actions: unread envelope, no accents, no CRM eye button"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - ".agents/rules/web/ui.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/icon/system/README.md"
  - "apps/web/src/components/icon/system/regular/envelope-dot.svg"
  - "apps/web/src/features/block-email/component/useEmailThreadTools.tsx"
  - "apps/web/src/features/block-email/views/email-thread-parts.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/privacy/privacy.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/privacy/thread-menu-fixture.tsx"
  - "apps/web/src/features/crm/components/thread-exclusion-button.tsx"
  - "apps/web/src/features/crm/thread-exclusion-adapter.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "docs/CRM_EMAIL_PRIVACY.md"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(email): tidy thread header actions: unread envelope, no accents, no CRM eye button

[#13388](https://github.com/macro-inc/macro/pull/13388), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

MACRO-7506. The email thread header's actions didn't read consistently:

- **Mark as unread** showed a plain envelope, which doesn't say what the action sets.
- **Mark as read** and **Mark as not done** drew their icons in the accent colour, unlike the other header actions. Not done's accent was left over from when that button showed a done check.
- The **CRM exclusion** (eye) button duplicated the title menu's Exclude from CRM action.

## Fix

- New system icon `regular/envelope-dot.svg`: the envelope with its top-right corner opened around a filled dot. The dot is part of the glyph, in `currentColor` like the envelope. The gap around it is drawn, not a coloured cutout.
- Mark as unread uses the new icon everywhere it showed an envelope:
  - the thread header button (`email-thread-parts.tsx`);
  - the desktop title menu and the mobile thread menu (`useEmailThreadTools.tsx`);
  - the list and context menus (`createSoupEntityActions.ts`).

  Command-menu and hotkey entries have no icon.
- Mark as read and Mark as not done in the thread header use the normal header icon colour. The reminder bell keeps its accent while a reminder is set: it shows a state, not an action. `.agents/rules/web/ui.md` records the rule and this exception.
- The thread header no longer has the CRM exclusion button.
  - Deleted `ThreadExclusionButton`, the `controls.crmExclusion` slot and its tooltip message (`crm.privacyExcludedThread`).
  - **Exclude thread from CRM** / **Remove from excluded threads** stay in the desktop title menu and the mobile thread menu, unchanged.
- The CRM privacy browser suite now drives the menu where it used the header button. Its fixture gets a stand-in for another open view's menu, which the cursor-paging test triggers.
- Docs updated: the icon README's action table, `apps/web/AGENTS.md`, `features/crm/README.md`, `docs/CRM_EMAIL_PRIVACY.md` and `docs/agent-guide/crm.md`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/privacy/privacy.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/privacy/thread-menu-fixture.tsx`

## Prior art

_not recorded_
