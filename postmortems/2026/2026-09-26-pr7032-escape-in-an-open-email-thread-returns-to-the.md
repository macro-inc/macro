---
pr: 7032
title: "fix(email): Escape in an open email thread returns to the breadcrumb list"
date: 2026-09-26
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(email): Escape in an open email thread returns to the breadcrumb list

[#7032](https://github.com/macro-inc/macro/pull/7032), merged 2026-09-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In the Email view (`/app/component/mail`), pressing `Escape` inside an open thread (with focus outside any input) now takes you back to the list you came from in the breadcrumbs (e.g. `Noise > <subject>` → `Noise`), matching a click on the tab crumb.

Previously the thread's `Escape` handler (`handlers.cancel`) only collapsed/unfocused a message and returned `false` when there was nothing to unwind, so `Escape` did nothing in the common case of a freshly opened thread.

## How it was found

_not recorded_

## Prevention

- `bun run check` (tsc + biome) and `just check` pass; vitest suites for `email-view`, `email-thread`, and `core/hotkey` pass (27 files, 171 tests).
- Verified in the browser on the local Cloud stack with the `team-perms` seed:
  - `Signal > Welcome to Acme` + `Escape` → returns to the `Signal` list, URL back to `/app/mail`.
  - `All > Contract renewal` + `Escape` → returns to the `All` list (`?s0.mail.tab=all` preserved).
  - Typing in the reply composer and pressing `Escape` stays on the thread.
  - After returning, the originating row stays focused: `Enter` reopens it and arrow keys move focus.

[email_escape_returns_to_breadcrumb_list.mp4](https://cursor.com/agents/bc-7d1f66ce-1df4-40e3-a2a8-d8a3f0f2734a/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Femail_escape_returns_to_breadcrumb_list.mp4)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-7d1f66ce-1df4-40e3-a2a8-d8a3f0f2734a?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-7d1f66ce-1df4-40e3-a2a8-d8a3f0f2734a&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
