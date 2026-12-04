---
pr: 9293
title: "fix(reminders): prompt for a time in the Remind me input placeholder"
date: 2026-11-01
area: "reminders"
crates:
  - "web"
paths:
  - "apps/web/src/features/reminders/components/email-reminder-form.tsx"
  - "docs/agent-guide/reminders.md"
severity: user-facing
source: backfilled
---

# fix(reminders): prompt for a time in the Remind me input placeholder

[#9293](https://github.com/macro-inc/macro/pull/9293), merged 2026-11-01.

## Symptom

_not recorded_

## Root cause

The email **Remind me** picker's input used `Remind me: <thread subject>` as its placeholder. The input only accepts time expressions (`in 2 hours`, `tomorrow 9am`), so the placeholder read like a prompt to type a reminder description.

MACRO-4503

## Fix

- `email-reminder-form.tsx`: the placeholder now reads `Type a time, like tomorrow 9am`. It matches the picker's empty state hint and is short enough to fit a 320px phone input without truncating. The thread subject is still the dialog's screen reader description.
- The surface has no translated strings yet, so the placeholder stays a literal to match it, per the i18n rule.
- `docs/agent-guide/reminders.md`: updated the placeholder description.

[Remind me picker on desktop](https://cursor.com/agents/bc-b693889b-6134-420d-98e3-153907f9eaf9/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fremind-me-placeholder-desktop.png)
[Remind me picker on phone](https://cursor.com/agents/bc-b693889b-6134-420d-98e3-153907f9eaf9/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fremind-me-placeholder-phone.png)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-b693889b-6134-420d-98e3-153907f9eaf9?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-b693889b-6134-420d-98e3-153907f9eaf9&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
