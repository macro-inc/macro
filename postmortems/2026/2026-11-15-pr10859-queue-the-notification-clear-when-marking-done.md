---
pr: 10859
title: "fix(desktop): queue the notification clear when marking done offline"
date: 2026-11-15
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/actions/graphql-done-operation.test.ts"
  - "apps/web/src/features/next-soup/actions/graphql-done-operation.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/lib/i18n/locales/en/entity-actions.ts"
severity: user-facing
source: enriched
---

# fix(desktop): queue the notification clear when marking done offline

[#10859](https://github.com/macro-inc/macro/pull/10859), merged 2026-11-15.

## Symptom

Marking an email thread done offline queued the archive but left its notifications uncleared after reconnect.

## Root cause

The entity-wide notification operation in `graphql-done-operation.ts` depended on a live server response and had no durable offline path.

## Fix

When the server is unreachable, the operation writes known notification IDs through the durable ID-scoped mutation queue. Undo reverses the same IDs, and the action reports a specific notification-clear failure when appropriate.

## How it was found

A report and unit reproduction showed that the entity write failed without queueing the known IDs.

## Prevention

`apps/web/src/features/next-soup/actions/graphql-done-operation.test.ts` covers the offline fallback.

## Prior art

- [#7391](https://github.com/macro-inc/macro/pull/7391): Earlier immediate GraphQL Done and Undo behavior.
