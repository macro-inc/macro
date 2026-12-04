---
pr: 11755
title: "fix(desktop): keep Ctrl+. working in Email after the reading pane opens"
date: 2026-11-21
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/hotkey/eclipse-override.test.ts"
  - "apps/web/src/lib/core/hotkey/hotkeys.ts"
severity: user-facing
source: enriched
---

# fix(desktop): keep Ctrl+. working in Email after the reading pane opens

[#11755](https://github.com/macro-inc/macro/pull/11755), merged 2026-11-21.

## Symptom

After opening the reading pane with Shift+V, Ctrl+. stopped toggling Email's navigation.

## Root cause

The loading skeleton mounted a second view shell whose same-token registration replaced the live shortcut. Disposing it removed the only registered command.

## Fix

In `core/hotkey/hotkeys.ts`, an owner-bound same-token override can give the previous command back when disposed. The live command survives a temporary skeleton shell.

## How it was found

A native desktop harness reproduced the shortcut working before Shift+V and failing afterward.

## Prevention

`core/hotkey/eclipse-override.test.ts` covers restoration after an owner-bound override is disposed.

## Prior art

None found.
