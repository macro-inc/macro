---
pr: 991
title: "fix(notifications): give each Notifications split its own row ids for screen readers"
date: 2026-12-11
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications-inbox/AGENTS.md"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-scroll-anchor.test.ts"
  - "apps/web/src/features/notifications-inbox/primitives/inbox-scroll-anchor.ts"
  - "apps/web/src/features/notifications-inbox/views/condensed-notification-row.tsx"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
severity: user-facing
source: written
---

# fix(notifications): give each Notifications split its own row ids for screen readers

[#991](https://github.com/macro-inc/macro-internal/pull/991).

## Symptom

With two Notifications splits open, arrowing through the second list made a
screen reader follow the first split's rows: the active row it announced, and
that row's states, came from the other list.

## Root cause

Each row, stack item and date header used its list key (such as
`channel:<id>#top_level`) as its DOM `id`, and the list's `role="grid"` named
the focused row with `aria-activedescendant={list.focus.key()}`. Both splits
render the same keys, so the id reference resolved to the first matching
element in the document: the first split's row.

## Fix

The view takes a per-instance prefix from `createUniqueId` and builds every
row, stack item, condensed row and date header id, and `aria-activedescendant`,
with `rowElementId(key)`. The list key stays the logical key for focus,
selection and swipes. The scroll hold from #978 compares ids read from its own
list, so it works unchanged.

## How it was found

Code review of #978, which fixed another effect of the same duplicate ids.
Confirmed on dev with Chrome's accessibility tree as a screen reader proxy:
before the fix, every arrow step in the second list resolved to a row outside
that list; after it, each step in either list resolved to its own focused row,
including expanded stacks and the condensed display.

## Prevention

No unit test: the defect is ARIA wiring inside the Notifications view, which
the web testing rules keep out of jsdom (no mounting views with mocked
collaborators), and no CI-wired browser suite opens two Notifications splits.
The feature's AGENTS.md now says row element ids are per list and built with
`rowElementId`.

## Prior art

- [#978](https://github.com/macro-inc/macro-internal/pull/978): the same duplicate ids made the scroll hold measure the other split's card; it scoped that lookup to the list.
- The CRM record list (`features/crm/views/record-item-list.tsx`) and the Agents sidebar (`features/agents-view/components/AgentsSidebar.tsx`) already prefix row ids with `createUniqueId`; this follows them.
- No earlier fix for duplicate ids across splits was found.
