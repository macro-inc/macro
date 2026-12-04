---
pr: 2557
title: "fix(md): autofocus empty title editor after connect root"
date: 2026-04-14
area: "md"
crates: []
paths:
  - "js/app/packages/block-md/component/TitleEditor.tsx"
severity: user-facing
source: enriched
---

# fix(md): autofocus empty title editor after connect root

[#2557](https://github.com/macro-inc/macro/pull/2557), merged 2026-04-14.

## Symptom

An empty Markdown title could fail to receive autofocus when opening the editor.

## Root cause

In `TitleEditor.tsx`, autofocus depended on data readiness without checking whether the editor root had connected.

## Fix

Set `rootConnected` when wiring the root. Gate the mount autofocus on the requested behavior, root connection, and ready data.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
