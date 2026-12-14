---
pr: 1472
title: "fix(crm): show only the field name in Add to pipeline's new company and person"
date: 2026-12-14
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/views/add-pipeline-record.tsx"
  - "postmortems/2026/2026-12-14-pr1472-show-only-the-field-name-in-add-to-pipeline-s-new-company-and-person.md"
severity: user-facing
source: written
---

# fix(crm): show only the field name in Add to pipeline's new company and person

[#1472](https://github.com/macro-inc/macro-internal/pull/1472).

## Symptom

In Add to pipeline, a new company's Domain field read "Domain (optional),
like acme.com" and a new person's Email field read "Email, like
jane@example.com": a field name and an example in one placeholder.

## Root cause

This dialog builds its own new company and new person fields with
hard-coded text, so the New company and New contact fixes, which changed
their translated messages, never reached it.

## Fix

Both placeholders, and the inputs' accessible names, use `crm.domain` and
`crm.email`, the messages New company and New contact use. Placeholder and
name come from one message, so they stay the same once it is translated.
The invalid-domain message keeps its example.

## How it was found

A search for the old wording while fixing New contact and New company in
#1464.

## Prevention

None added: unit tests may not assert copy (FE-55). #1464's postmortem said no
create dialog field paired its name with an example any more; it missed this
one because the text was hard-coded rather than a message. Search for the
wording itself (`rg "like acme.com"`), not only the message keys. The rest of
this dialog is still hard-coded English.

## Prior art

- #1464: New contact's Email and New company's Domain got the same change.
- #1457: New contact's Role and LinkedIn got the same change.
