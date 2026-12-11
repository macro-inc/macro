---
pr: 969
title: "fix(split-layout): open a view from the split header while another split shows it"
date: 2026-12-11
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/claimed-replace.test.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: written
---

# fix(split-layout): open a view from the split header while another split shows it

[#969](https://github.com/macro-inc/macro-internal/pull/969).

## Symptom

Choosing Notifications from a split header's view switcher did nothing while
another split showed Notifications. The same happened for For You, Passwords,
Activity, Agents, Calls and Customers; Email, Tasks, Drive and Chat worked.

## Root cause

The failing views' routes declare a single-owner `claim`. `openWithSplit`
allowed the duplicate the switcher asked for, but its replace branch called
`SplitHandle.replace`, which never passed `allowDuplicate` on to
`router.navigatePane`. The router's claims check then handed the visit to the
split already holding the claim. The new-split branch did forward it, so only
replacing a split was affected.

## Fix

A split replace forwards `allowDuplicate` to the router when the open is aimed
at a split and lands on the shell's own claim (`component:<id>`). Untargeted
opens (rail, Go To) still bring up the open split, and an entity hosted by a
shell (a CRM record) still stays in one split.

## How it was found

A user report, reproduced in a unit test over the real route table.

## Prevention

`claimed-replace.test.ts` switches each claimed view from a split while
another shows it, from an inactive split, and from the rail, and checks that a
duplicate-allowed CRM record still stays in one split.

## Prior art

[#1886](https://github.com/macro-inc/macro/pull/1886) postmortems/2026/2026-03-11-pr1886-not-able-to-create-duplicate-block-splits-with.md: the same `allowDuplicate` was not forwarded to split creation; that fix covered new splits only, not replacing one.
