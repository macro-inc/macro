---
pr: 918
title: "fix(crm): drop spaces typed into domain fields and let Enter pick a lone Add company"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/components/company-domain-property.test.tsx"
  - "apps/web/src/features/crm/components/company-domain-property.tsx"
  - "apps/web/src/features/crm/components/record-search.test.tsx"
  - "apps/web/src/features/crm/components/record-search.tsx"
  - "apps/web/src/features/crm/components/record-value-editor.tsx"
  - "apps/web/src/features/crm/core/company.test.ts"
  - "apps/web/src/features/crm/core/company.ts"
  - "apps/web/src/features/crm/views/add-pipeline-record.test.tsx"
  - "apps/web/src/features/crm/views/add-pipeline-record.tsx"
  - "apps/web/src/features/crm/views/create-company.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): drop spaces typed into domain fields and let Enter pick a lone Add company

[#918](https://github.com/macro-inc/macro-internal/pull/918).

## Symptom

The company domain fields (**Add domain**, **New company** and a pipeline's new
company) accepted a typed or dictated space, quote or angle bracket and then
marked the value invalid, although no domain, website or email address holds
them. In a pipeline's **Add deal** dialog, typing a name with no match left
**Add company “…”** as the only row, and Enter did nothing until an arrow key
highlighted it.

## Root cause

#906 gave the three fields one reader that turns a pasted website or email
address into a bare domain, but it ran only on paste and on leaving the field;
typing went into the value unfiltered and relied on the invalid marking. The
record search is a Kobalte combobox, which clears its focused key after every
input change and never sets it again, so Enter had no row to pick.

## Fix

A shared filter drops what no domain, website or email address holds as it is
typed, keeping the caret in place as the LinkedIn field does, and filters an
input method's text once it is confirmed. The record search sets the first row
as focused on a microtask after Kobalte's clear, as the time zone picker does,
but only when the search changes or the highlighted row leaves the list, so a
reload of the team's records keeps a row reached with the arrow keys. With a
row now highlighted while composing, a native keydown listener keeps the Enter
that confirms an input method's text from picking it.

## How it was found

The dev walk of #906 (company domains from pasted websites).

## Prevention

`record-search.test.tsx` covers Enter on the first match and on a lone
**Add company**, an arrowed row surviving a reload, and a composing Enter
picking nothing. `company-domain-property.test.tsx` and
`add-pipeline-record.test.tsx` cover a space dropped as entered, the caret, and
an input method's text filtered on `compositionend`; `company.test.ts` pins
what the filter drops and keeps. Each fails without the fix.

## Prior art

- [#906](https://github.com/macro-inc/macro-internal/pull/906): one reader for
  a pasted website or email domain across the three fields; it left typing
  unfiltered, which this closes.
- [#592](https://github.com/macro-inc/macro-internal/pull/592): the LinkedIn
  field's in-field rule and its drop-as-typed filter are the precedent here.
- [#879](https://github.com/macro-inc/macro-internal/pull/879): Kobalte clears
  the focused key after each input change; set the first key on a microtask.
- [#403](https://github.com/macro-inc/macro-internal/pull/403): a highlight the
  person moved must stay put while its row is listed, which a reload of live
  records would otherwise undo.
