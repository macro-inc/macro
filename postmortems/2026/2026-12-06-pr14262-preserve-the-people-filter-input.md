---
pr: 14262
title: "fix(email): preserve typed People filters while options refresh"
date: 2026-12-06
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchable-multi-select.tsx"
severity: user-facing
source: written
---

# fix(email): preserve typed People filters while options refresh

## Symptom

An address typed into the People filter could vanish from the menu before it could be added.

## Root cause

A refresh replaced the controlled combobox's selection objects. Kobalte reset the typed value when the selection keys were recomputed, which also removed the option created from that value.

## Fix

Keep the controlled selection stable when the selected IDs are unchanged, so
an options refresh leaves the query intact. A person selecting or deselecting
an entry still clears it.

## How it was found

Both attempts in browser run 47544110965 show the typed option appear and disappear while the People submenu remains open.

## Prevention

The browser fixture refreshes a selected person's label and reorders the
selections during typing. It checks that the query survives the refresh and
clears on explicit deselection. The full-stack journey verifies that a typed
address still narrows the mail list.

## Prior art

- [#10167](https://github.com/macro-inc/macro/pull/10167) added the People conditions and inline entry creation for filtered mail views.
