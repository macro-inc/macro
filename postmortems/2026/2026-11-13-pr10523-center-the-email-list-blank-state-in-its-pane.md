---
pr: 10523
title: "fix(email): center the email list blank state in its pane"
date: 2026-11-13
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailEmptyState.tsx"
severity: user-facing
source: backfilled
---

# fix(email): center the email list blank state in its pane

[#10523](https://github.com/macro-inc/macro/pull/10523), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

The email list's blank states rendered left-aligned, so their illustration and copy sat against the sidebar instead of in the list pane. It reads as a layout bug once the reading pane narrows the list.

`EmptyStatePanel` defaults to a left-aligned column on purpose: that column lines up with the agent pane's chat input at wide widths. The email list is never that surface, and its search, filter and no-inbox states already opted into the `centered` variant — only the connect-email state and the per-tab fallback copy were left behind.

## Fix

- `EmailEmptyState`: pass `centered` to the connect-email panel and the per-tab fallback panel, so every branch of that switch centers in the list pane.

Before (left-aligned) and after (centered), Drafts with the reading pane on:

[Email list blank state before and after: left-aligned against the sidebar, then centered in the list pane](https://cursor.com/agents/bc-99f8397f-481c-4820-be59-04de8f3277d2/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Femail-blank-state-before-after.png)

With the reading pane off, the list fills the pane and the state centers in it:

[Email list blank state centered with the reading pane off](https://cursor.com/agents/bc-99f8397f-481c-4820-be59-04de8f3277d2/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Femail-blank-state-centered-no-reading-pane.png)


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-99f8397f-481c-4820-be59-04de8f3277d2?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-99f8397f-481c-4820-be59-04de8f3277d2&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
