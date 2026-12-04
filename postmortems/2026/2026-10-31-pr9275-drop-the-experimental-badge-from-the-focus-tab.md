---
pr: 9275
title: "fix(email): drop the Experimental badge from the Focus tab"
date: 2026-10-31
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailHeader.tsx"
  - "apps/web/src/features/email-view/components/EmailSidebar.tsx"
  - "apps/web/src/features/email-view/constants.ts"
  - "apps/web/src/features/email-view/email-view.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): drop the Experimental badge from the Focus tab

[#9275](https://github.com/macro-inc/macro/pull/9275), merged 2026-10-31.

## Symptom

_not recorded_

## Root cause

On phones the first email pill read `Focus · Experimental`, which made it much wider than the other pills. The label no longer earns that space. Tracks MACRO-4499.

## Fix

- Remove the `badge` field from `EmailTabItem` and delete `EMAIL_FOCUS_TAB` (`email-view/constants.ts`); its only purpose was carrying the badge.
- Mobile pills (`email-view.tsx`) still put Focus first, then the remaining tabs, with plain labels.
- Drop the badge from the touch sidebar's Focus row (`EmailSidebar.tsx`) and from the desktop header when Focus is open (`EmailHeader.tsx`), so Focus is labeled the same on every platform.
- Update the Focus paragraph in `docs/agent-guide/email.md`.

[Mobile email pills with a plain Focus pill](https://cursor.com/agents/bc-941907b3-5dab-4859-97a4-5cb88431acb4/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Femail-focus-pill-mobile.png)
[Desktop email header with Focus selected and no badge](https://cursor.com/agents/bc-941907b3-5dab-4859-97a4-5cb88431acb4/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Femail-focus-header-desktop.png)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-941907b3-5dab-4859-97a4-5cb88431acb4?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-941907b3-5dab-4859-97a4-5cb88431acb4&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
