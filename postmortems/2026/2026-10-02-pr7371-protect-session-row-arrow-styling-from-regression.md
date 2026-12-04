---
pr: 7371
title: "fix(home): protect session row arrow styling from regression"
date: 2026-10-02
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/chat-tips.tsx"
  - "apps/web/src/features/home/home-recent-sessions.tsx"
severity: user-facing
source: backfilled
---

# fix(home): protect session row arrow styling from regression

[#7371](https://github.com/macro-inc/macro/pull/7371), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Adds extensive documentation and defensive constants around the navigation arrow icons in home session rows to ensure they remain **black** (using `text-ink-extra-muted`) and never regress to white.

## How it was found

_not recorded_

## Prevention

- Ran `just check` - all lint and formatting checks pass
- No functional changes - arrow styling remains identical (`text-ink-extra-muted`)


<div><a href="https://cursor.com/agents/bc-0c007c44-5248-4937-bb22-b9d0f94ea2e5?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-0c007c44-5248-4937-bb22-b9d0f94ea2e5&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
