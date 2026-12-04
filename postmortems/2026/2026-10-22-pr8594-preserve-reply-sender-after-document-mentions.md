---
pr: 8594
title: "fix(home): preserve reply sender after document mentions"
date: 2026-10-22
area: "home"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/home/components/HomeListEntity.tsx"
  - "apps/web/src/features/home/components/home-press.test.tsx"
  - "docs/agent-guide/home.md"
severity: user-facing
source: enriched
---

# fix(home): preserve reply sender after document mentions

[#8594](https://github.com/macro-inc/macro/pull/8594), merged 2026-10-22.

## Symptom

A Home thread row could display the thread author's name as the reply sender after a document mention notification arrived.

## Root cause

`HomeThreadTitle` chose notification senders only for reply and user-mention tags, so a newer document mention fell through to the thread author.

## Fix

Use the latest scoped notification's sender in `HomeListEntity.tsx`. Fall back to the author when there is no notification.

## How it was found

_not recorded_

## Prevention

`home-press.test.tsx` covers a reply followed by a document mention and a later bot response.

## Prior art

- [#8366](https://github.com/macro-inc/macro/pull/8366): handled mention senders in the same Home channel thread rows.
