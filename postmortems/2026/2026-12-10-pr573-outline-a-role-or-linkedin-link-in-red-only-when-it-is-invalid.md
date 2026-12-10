---
pr: 573
title: "fix(crm): outline a role or LinkedIn link in red only when it is invalid"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/components/value-change.ts"
  - "apps/web/src/features/crm/components/contact-role-property.tsx"
  - "apps/web/src/features/crm/components/contact-linkedin-property.tsx"
  - "apps/web/src/features/crm/views/contact-properties.tsx"
  - "apps/web/tests/functional/crm-role-linkedin.spec.ts"
  - "apps/web/tests/functional/crm-role-linkedin/fixture.tsx"
  - "postmortems/2026/2026-12-10-pr573-outline-a-role-or-linkedin-link-in-red-only-when-it-is-invalid.md"
severity: user-facing
source: written
---

# fix(crm): outline a role or LinkedIn link in red only when it is invalid

[#573](https://github.com/macro-inc/macro-internal/pull/573), opened 2026-12-10.

## Symptom

When a role or LinkedIn save was refused for a reason other than the value
(lost access, a server error), Record details outlined the typed value in red
and marked it invalid. The message under it said to try again, but the field
said the value was wrong.

## Root cause

`RoleEditor` and `LinkedinEditor` set `aria-invalid` (which the shared `Input`
draws as a red outline) from any error. `createValueChange`, which runs their
saves, kept only the refusal's message, so the editors couldn't tell a bad
value from any other refusal.

## Fix

`createValueChange` takes an optional `invalidValue` check and keeps its answer
beside the message, cleared with it. `ContactRoleList` and
`ContactLinkedinList` take that check from their caller (a 400, as the phone
field does), and the editors outline only for it, plus a blank role. The email
and domain editors that share the helper don't pass the check and never set
`aria-invalid`, so they are unchanged.

## How it was found

While fixing the same defect in the phone field (#569), the role and LinkedIn
editors turned out to use the same `aria-invalid={!!error()}` pattern.

## Prevention

A new functional fixture and spec, `crm-role-linkedin.spec.ts`, refuse each
field's save with a server error, a 403 and a 400 through `?refuse=<code>`.
They assert the message, that only the 400 marks the value invalid, and that
the value stays. Both fail without the fix; the existing unit test still
covers the blank-role mark.

## Prior art

- [#569](https://github.com/macro-inc/macro-internal/pull/569)
  `postmortems/2026/2026-12-10-pr569-outline-a-phone-number-in-red-only-when-it-is-invalid.md`:
  the same fix for the phone field, whose list keeps its own error state. This
  change brings the same rule to the editors that share `createValueChange`.
