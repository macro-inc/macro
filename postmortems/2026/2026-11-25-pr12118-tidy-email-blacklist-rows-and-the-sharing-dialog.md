---
pr: 12118
title: "fix(crm): tidy email blacklist rows and the sharing dialog's spacing"
date: 2026-11-25
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/crm/browser-test/privacy/preview-adapters.ts"
  - "apps/web/src/features/crm/browser-test/privacy/privacy.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/privacy/selective.browser.e2e.ts"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "apps/web/src/features/settings/primitives.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): tidy email blacklist rows and the sharing dialog's spacing

[#12118](https://github.com/macro-inc/macro/pull/12118), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Three rough edges in CRM email settings:

- A member saw a greyed-out **Remove** on every **Team blacklist** row, including a domain they had just added. The section already says only admins can remove a domain, so the disabled buttons were a column of controls nobody could use.
- In the phone settings sheet, a long domain pushed **Remove** onto its own indented line while short domains kept it inline, so row heights jumped down the list.
- In the email sharing dialog (the CRM banner's **Review and opt in**, or **Email contribution settings** on a company), the sections had no vertical gap: each heading sat flush under the card above it.

## Fix

- **Hide, don't disable, an admin-only action.** Team blacklist rows render **Remove** only for people who can remove a team domain. This follows Team > Members, which renders no member menu for people who can't manage members, and CRM's own Email sync > Blocked domains, which already hides **Unblock** from members. My blacklist is unchanged: every member can remove their own domains.
- **The domain wraps, Remove stays put.** Blacklist rows keep their row from wrapping and let the domain wrap anywhere beside **Remove**. The phone settings sheet adds `flex-wrap` to every `SettingsRow`, which is right for wide controls but not for a long label beside one small button, so the override is on these rows only.
- **Section spacing comes from the settings layout.** A new `SettingsSections` primitive owns the gap between sections (`gap-8`, or `gap-6` in the phone settings sheet). `SettingsPage` now renders its body with it, and the dialog wraps its sections in it. The dialog's old `gap-4` never reached the sections, because `Panel.Body scroll` puts its class on the scroll viewport, not on the element holding them.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/privacy/preview-adapters.ts`
- `apps/web/src/features/crm/browser-test/privacy/privacy.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/privacy/selective.browser.e2e.ts`

## Prior art

_not recorded_
