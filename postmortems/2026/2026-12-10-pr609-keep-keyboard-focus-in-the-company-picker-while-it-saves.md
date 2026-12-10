---
pr: 609
title: "fix(crm): keep keyboard focus in the company picker while a chosen company saves"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/components/contact-company-property.tsx"
  - "apps/web/src/features/crm/README.md"
  - "postmortems/2026/2026-12-10-pr609-keep-keyboard-focus-in-the-company-picker-while-it-saves.md"
severity: user-facing
source: written
---

# fix(crm): keep keyboard focus in the company picker while a chosen company saves

[#609](https://github.com/macro-inc/macro-internal/pull/609), opened 2026-12-10.

## Symptom

On a person's page on desktop, choosing a company in the Company picker with
the keyboard left focus on the page while the choice saved. After a refusal,
focus stayed there, so the next key went nowhere and Retry had to be found
again from the top.

## Root cause

The picker's wrapper was `inert` while the save ran, to keep a second choice
out. The browser moves focus off an element inside an inert subtree, as it does
off a control that becomes `disabled`. For a person with a work address and no
company, the first company also makes the field read-only as soon as the
server commits, while the save still refreshes the caches, and the editor
swapped the picker for the read-only name mid-save.

## Fix

The wrapper stays dimmed and `aria-busy` but is no longer inert. A second
choice was already ignored while a save runs (`select` returns early), and the
popover cannot close mid-save, so the inert added nothing but the focus loss.
The picker stays mounted until the save ends, and success returns focus to the
Company value wherever it now is (`focusValue`).

## How it was found

Reviewing the editors' focus fix in #597, which removed the same pattern from
Save, Add and Retry on the same page.

## Prevention

The CRM README's focus rule now names the picker: dimmed, not `inert`, while it
saves. There is no functional test: the picker needs the company search and
quick-access providers, which no test page provides; it is checked on dev.

## Prior art

- [#597](https://github.com/macro-inc/macro-internal/pull/597)
  `postmortems/2026/2026-12-10-pr597-keep-keyboard-focus-on-save-add-and-retry-while-they-save.md`:
  the same focus loss from `disabled` on the editors' buttons.
- [#588](https://github.com/macro-inc/macro-internal/pull/588)
  `postmortems/2026/2026-12-10-pr588-keep-keyboard-focus-on-remove-while-its-save-runs.md`:
  the same for the rows' Remove.
- [#9638](https://github.com/macro-inc/macro/pull/9638): added the picker with
  the inert wrapper.
