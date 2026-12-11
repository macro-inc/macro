---
pr: 920
title: "fix(crm): keep a person's controls working after the cache resets"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - ".agents/rules/web/solid.md"
  - "apps/web/src/features/crm/components/contact-company-property.tsx"
  - "apps/web/src/features/crm/views/contact-properties.tsx"
  - "apps/web/src/features/crm/views/contact-visibility-button.tsx"
  - "apps/web/src/features/crm/views/record-actions.tsx"
  - "apps/web/tests/functional/crm-record-privacy.spec.ts"
  - "apps/web/tests/functional/crm-record-unavailable/fixture.tsx"
severity: user-facing
source: written
---

# fix(crm): keep a person's controls working after the cache resets

[#920](https://github.com/macro-inc/macro-internal/pull/920).

## Symptom

On a phone, after moving a person into a private company, the person's Who can see this control stopped opening: a tap or Enter did nothing and the badge could keep showing Team until the page was reloaded. The console logged "Stale read from <Show>."

## Root cause

The move made the app empty its cache (a team visibility change retires cached data), so the person's header went away and came back. Solid compiles a JSX prop written as `a && b` or `cond ? x : y` on reactive values to a getter that builds a new memo on every read. The company field's `editable` and `removable`, the visibility action's `parentPending` and the Email action's `recipients` were written that way and read the contact, and event handlers read them (the field's open and save, its phone sheet's `transitionend` listener, the action's submit, Email's click), where nothing owns the memos they build. When the cache emptied, the header's `<Show when={props.contact}>` disposed its content, a leaked memo re-ran against the gone contact and threw, and Solid abandoned that update with the old header still on screen: the same nodes, no longer connected to any state, so the control looked present but was dead.

## Fix

Those values are memos the components own, passed down as plain values, and the company sheet's `open` is one too. Nothing is created on a handler's read any more, and the owned memos are disposed with the header. The web Solid rule now says a prop a handler reads is an owned memo.

## How it was found

A phone dev walk of the private CRM records rollout.

## Prevention

`tests/functional/crm-record-privacy.spec.ts` opens and closes a person's company picker, empties the fixture's cache the way the app retires it, and expects Who can see this to open, on desktop and on a touch phone (where the picker is a sheet). It fails without the change.

## Prior art

- [#12271](https://github.com/macro-inc/macro/pull/12271): dropdown items created unowned memos the same way; fixed in the shared component.
- #661: a conditional prop read from a handler leaked a memo, and a status change then broke the board with "Stale read from <Show>"; the fix read the value once in a memo the component owns, as here.
- [#13759](https://github.com/macro-inc/macro/pull/13759): a menu read a disposed `<Show>` accessor after awaiting a refresh, the same error from a continuation instead of a leaked memo.
- [#14001](https://github.com/macro-inc/macro/pull/14001): retiring the cache remounted views that kept access; why a visibility change empties the cache for the person who made it is tracked separately.
