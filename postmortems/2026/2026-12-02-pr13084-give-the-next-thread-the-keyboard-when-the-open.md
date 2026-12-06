---
pr: 13084
title: "fix(mail): give the next thread the keyboard when the open one moves on"
date: 2026-12-02
area: "mail"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.test.ts"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.ts"
severity: user-facing
source: enriched
---

# fix(mail): give the next thread the keyboard when the open one moves on

[#13084](https://github.com/macro-inc/macro/pull/13084), merged 2026-12-02.

## Symptom

Advancing from a focused thread in Mail's reading pane could leave the next thread without keyboard focus.

## Root cause

The list navigation replaced the thread and updated row focus without requesting focus for the new reader.

## Fix

In `use-email-detail-list-navigation.ts`, a successful replacement requests focus for the next thread when the active reader still owns the keyboard. Focus that moved to another split stays there.

## How it was found

_not recorded_

## Prevention

`use-email-detail-list-navigation.test.ts` covers keeping focus in the reader and yielding when another split took it.

## Prior art

None found.
