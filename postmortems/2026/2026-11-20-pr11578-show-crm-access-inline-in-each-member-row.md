---
pr: 11578
title: "fix(settings): show CRM access inline in each member row"
date: 2026-11-20
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/settings/TeamMembers.tsx"
  - "apps/web/src/features/settings/browser-test/team-agents/team-agents.browser.e2e.ts"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(settings): show CRM access inline in each member row

[#11578](https://github.com/macro-inc/macro/pull/11578), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

In Settings › Team › Members, admins see a CRM access control for each member. It was a full-width, two-line block under every row, and each owner and admin row repeated "Owners and admins always have access". The block doubled every row's height and didn't match the row's own controls (seat plan, role, remove).

## Fix

- `TeamMembers.tsx`: a member's CRM access is one compact switch, visible label **CRM**, after the member's seat plan and role, with Remove still last.
  - Its accessible name stays `CRM access for <name>`. The visible text is `aria-hidden` and the full name sits in an `sr-only` span of the same label, so clicking **CRM** still toggles it.
  - It is the shared `ToggleSwitch` at `sm`, the compact size, rather than the `md` settings rows use, because it sits among the row's `text-xs` menus. The label keeps the primitive's order (track, then text), as the other compact labelled switches do.
- Owner and admin rows show nothing for CRM. One muted line under the list says "Owners and admins always have CRM access."
- Rows stay one line where they fit.
  - A row with the switch keeps 12rem for its avatar and name (about 140px of name). When the row can't fit that beside its controls (phones, narrow splits), the controls wrap below the name, right-aligned, instead of squeezing it.
  - Rows without the switch keep their current one-line layout.
  - On touch the switch keeps its 44px target without making its row taller.
- The controls may wrap among themselves rather than overflow the row. A Max seat showing **Keep Max** next to the switch fits down to 320px.
- `en/crm.ts`: adds `memberAccessShort`, rewords `memberAccessAlways` for its list-level use, and drops `memberAccess`, which nothing uses now. No other language had these keys yet.
- Team-agents browser suite:
  - The layout test runs with and without seat plans at 1440px, 820px touch, and 390, 360 and 320px phones. It checks:
    - row heights against the same roster with the switch hidden;
    - every control against the row's own padding;
    - the switch's position and that Remove is last;
    - that a phone shows the member's name in full;
    - 44px touch targets.
  - A phone test covers a Max seat with **Keep Max**.
  - The suite's existing CRM tests looked the switch up by a `group` name its root never had, so they failed on main (CI doesn't run this suite). They now find the switch by its own name.
- Docs: the CRM agent guide's member-access paragraph, and the `apps/web/AGENTS.md` member-row rule, which described a phone layout that main no longer has.

Outside the flag: each icon-only Remove button is now named after its member ("Remove <name>"). And when a row's controls alone are wider than the row, they now wrap inside it instead of being clipped by the card.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/browser-test/team-agents/team-agents.browser.e2e.ts`

## Prior art

_not recorded_
