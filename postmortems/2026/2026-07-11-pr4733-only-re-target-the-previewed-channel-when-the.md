---
pr: 4733
title: "fix(preview): only re-target the previewed channel when the selection changes"
date: 2026-07-11
area: "preview"
crates: []
paths:
  - "js/app/packages/app/component/PreviewPanel.tsx"
severity: user-facing
source: enriched
---

# fix(preview): only re-target the previewed channel when the selection changes

[#4733](https://github.com/macro-inc/macro/pull/4733), merged 2026-07-11.

## Symptom

A previewed channel could jump back to a message the user had dismissed when unrelated notifications changed.

## Root cause

The render effect in `PreviewPanel.tsx` tracked the live selected entity and the notification accessor read during navigation.

## Fix

`PreviewPanelContent` keys the effect on a memoized selected entity ID and uses `on` to untrack the navigation body. Same-row click handling remains imperative.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4711](https://github.com/macro-inc/macro/pull/4711): Added target activation for channel notifications in the same preview panel.
