---
pr: 1817
title: "fix(chat): include user name and email in AI chat instructions"
date: 2026-03-06
area: "chat"
crates: []
paths:
  - "js/app/packages/core/component/AI/constant/prompts.ts"
severity: user-facing
source: backfilled
---

# fix(chat): include user name and email in AI chat instructions

[#1817](https://github.com/macro-inc/macro/pull/1817), merged 2026-03-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- The AI chat system prompt was reading `userInfo().name` from `getLegacyUserPermissions`, which returns the stale `User."name"` column (null for most users)
- Now fetches `first_name`/`last_name` via `authServiceClient.getUserName()` — the same API the Account settings page uses, which reads from `macro_user_info`
- Also includes the user's email address in the prompt

## How it was found

_not recorded_

## Prevention

- [ ] Open AI chat and send a message
- [ ] Verify the AI knows your first/last name and email address (e.g. ask "what's my name?")
- [ ] Verify Account settings page still displays name correctly

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
