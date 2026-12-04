---
pr: 5989
title: "fix(agent-session): rename the split title by double-click, drop the pencil"
date: 2026-09-01
area: "agent-session"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitLabel.tsx"
  - "apps/web/src/lib/core/component/InlineTitleEditor.tsx"
severity: user-facing
source: backfilled
---

# fix(agent-session): rename the split title by double-click, drop the pencil

[#5989](https://github.com/macro-inc/macro/pull/5989), merged 2026-09-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The agent session split header was the only title in the app with a hover pencil and an always-focusable input, so a single click on the split tab dropped a caret into the session name. This makes it behave like the other titles: static text that renames in place on double-click, commit on blur/Enter, discard on Escape.

`InlineTitleEditor` stays the existing input (CRM headers). Pencil is gone; `autofocus` / `onExit` let a caller mount it on a gesture and tear it down on blur. `StaticSplitLabel` composes that with the same static span as the non-rename title — no `RenamableSplitTitle`.

Touch, which has no double-click, keeps a single tap. Renames still go through `agentHarnessServiceClient.rename` and `handleAgentSessionRenamed`.

## How it was found

_not recorded_

## Prevention

Manual pass against the local stack on a real agent session: hover shows no pencil, single click leaves the title alone, double-click edits, Enter commits, Escape reverts, and the name survives a reload.


<div><a href="https://cursor.com/agents/bc-2b32c0ce-41bb-4412-83fd-5432e05aaba6?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-2b32c0ce-41bb-4412-83fd-5432e05aaba6&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
