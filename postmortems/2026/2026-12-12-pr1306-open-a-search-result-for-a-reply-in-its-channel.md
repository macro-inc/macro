---
pr: 1306
title: "fix(channels): open a Search result for a reply in its channel"
date: 2026-12-12
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/createPreviewSelectionGuard.ts"
  - "apps/web/src/components/app/split-layout/contentInstanceRegistry.ts"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
severity: user-facing
source: written
---

# fix(channels): open a Search result for a reply in its channel

[#1306](https://github.com/macro-inc/macro-internal/pull/1306).

## Symptom

On desktop, clicking some channel-message results in Search, all of them
thread replies, opened Chat with the channel highlighted in the sidebar but
only "Select a conversation" in the content pane.

## Root cause

Not reproduced locally; this is the most likely cause from the code. Chat
clears its selection only when its preview guard refuses a conversation that
another owner already shows. The guard counted any other owner, including the
split Chat sits in, whose content can still name the channel while the router
turns that address into Chat. A refusal while Chat mounts yields quietly, as
for a restored layout, and with no previous conversation Chat fell back to its
empty page, leaving the channel selected in the rail.

## Fix

The guard passes over its own split's content. Another view in the same split
and any other split still block, so one split never holds two live previews of
an item. Sending a refused conversation to the split that shows it was left
out: the router cannot yet tell an explicit open from a restored layout, and a
restore must stay quiet.

## How it was found

A user report. Local reproduction across click, Enter, Shift-click, old
threads, Chat open beside Search and window widths did not show it, so the fix
follows the only paths in the code that lead to the empty page.

## Prevention

`createPreviewSelectionGuard.test.tsx` checks that the guard opens what only
its own split's content holds and still yields to another view in its split
and to another split.

## Prior art

None found for the guard counting its own split.
