---
pr: 1433
title: "fix(crm): keep a short name whole beside a long email or website in the People and Companies lists"
date: 2026-12-14
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/crm/views/company-grid-layout.tsx"
  - "apps/web/src/features/crm/views/contact-row.tsx"
  - "apps/web/tests/ui/database/list-rows.browser.e2e.ts"
  - "apps/web/tests/ui/database/list-rows.html"
  - "apps/web/tests/ui/database/list-rows.tsx"
  - "apps/web/tests/ui/database/vite.config.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-14-pr1433-keep-a-short-name-whole-beside-a-long-email-or-website-in-the-people-and-companies-lists.md"
severity: user-facing
source: written
---

# fix(crm): keep a short name whole beside a long email or website in the People and Companies lists

[#1433](https://github.com/macro-inc/macro-internal/pull/1433).

## Symptom

On desktop, a short name in the People or Companies list was cut when a long email or website sat beside it, while the email or website kept most of the row:

- People, in a 1,599 px window: the name lost 16 of its 138 px while the email kept 588 px.
- Companies, in a 1,024 px window: the name was cut while the website kept 374 px.

Phones were not affected, because their rows put the email or website on its own line.

## Root cause

The email or website beside the name had `shrink-[2]`. Flex shrinks each item by its width times its factor, so a long detail still passed part of the cut to a short name. This is the same rule the CRM pickers had before #1423 and #1432.

## Fix

- In both lists' wide rows, the email or primary domain is `min-w-0 flex-1 basis-0 truncate`. It takes only the room the name leaves, so a short name stays whole and a long one is cut only once its detail is gone.
- The narrow rows are unchanged.

## How it was found

The dev check of #1432 measured these rows, because they used the same class as the pickers it had just fixed.

## Prevention

A database browser fixture renders both lists' production wide layouts in a pane the width of the app's list pane, at 1,599 and 1,024 px. The spec checks three things:

- A short name stays whole.
- A name is cut only once its detail has no room left.
- A detail shows whenever the name is whole, and is cut only once it fills its column.

Test results:

- With the old classes, three of the four cases fail. Companies at 1,599 px has room for everything, so it passes on both.
- A detail that never shows fails all four.

## Prior art

- [#1423](https://github.com/macro-inc/macro-internal/pull/1423) and [#1432](https://github.com/macro-inc/macro-internal/pull/1432): the same `shrink-[2]` detail cut short names in the CRM company pickers and Add deal's search, and `flex-1 basis-0` on the detail fixed them. Those checks found these rows. When a layout rule is fixed in one place, look for the same class elsewhere.
- [macro-inc/macro#9092](https://github.com/macro-inc/macro/pull/9092): a sidebar view name collapsed in its header. The fix sized the name to its text and gave only the leftover width to the part that truncates, the same split as here.
- [#1153](https://github.com/macro-inc/macro-internal/pull/1153): the phone composer's thinking level hid the model name. Decide which part gives way first, and test it at the widths where they compete.
