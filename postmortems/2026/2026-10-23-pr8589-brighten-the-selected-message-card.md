---
pr: 8589
title: "fix(email): brighten the selected message card"
date: 2026-10-23
area: "email"
crates:
  - "marketing"
  - "web"
paths:
  - "apps/marketing/src/features/marketing/components/email/frozen/MessageCard.tsx"
  - "apps/web/src/features/email-message/components/message-card.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): brighten the selected message card

[#8589](https://github.com/macro-inc/macro/pull/8589), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

A selected message in an email thread sat on the same composer fill as the other cards, so it did not read as selected. The first pass matched the Account settings plan-row hover, and that wash was too strong on a message card.

## Fix

- Desktop selected message cards layer a 2% ink overlay on the composer fill. That sits above the faint 1% hover and below the 4% settings-row hover.
- Hover on an unselected card stays the existing faint tint. Touch selection is unchanged.
- The marketing frozen message card and the email agent guide match.

[Softer selected message card between an idle card and the settings hover](https://cursor.com/agents/bc-559d197b-9233-4508-8577-9623fa543fac/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fselected-email-softer.png)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-559d197b-9233-4508-8577-9623fa543fac?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-559d197b-9233-4508-8577-9623fa543fac&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
