---
pr: 1033
title: "fix(mcp-auth): keep the typed address when the email sign-in refuses it"
date: 2026-12-11
area: "mcp-auth"
crates:
  - "mcp_auth_proxy_service"
paths:
  - "services/mcp_auth_proxy_service/src/inbound/axum_router.rs"
  - "services/mcp_auth_proxy_service/src/inbound/axum_router/test.rs"
  - "services/mcp_auth_proxy_service/templates/email_sign_in.html"
  - "postmortems/2026/2026-12-11-pr1033-keep-the-typed-address-when-the-email-sign-in-refuses-it.md"
severity: user-facing
source: written
---

# fix(mcp-auth): keep the typed address when the email sign-in refuses it

[#1033](https://github.com/macro-inc/macro-internal/pull/1033).

## Symptom

When the MCP sign-in refused a code request (an address that can't sign in, an
invalid address, a rate limit), the email form came back empty, so the person
had to type the address again before correcting it.

## Root cause

The refusal branch of the email form's submit handler rendered the page with
no address, and the first step's email field had no `value` to show one; only
the code step carried the address forward, in hidden inputs.

## Fix

The page now takes the address a refused request asked for and renders it as
the field's value, through askama's escaping like every other value. The field
also caps an address at 254 characters and turns spellcheck and
autocapitalization off.

## How it was found

Walking the deployed sign-in page on dev: a refused address cleared the field.

## Prevention

`a_refused_address_stays_in_the_email_field` submits a refused address and
checks it is back in the field, and that markup in an address stays escaped.

## Prior art

- [#663](https://github.com/macro-inc/macro-internal/pull/663): added the code
  budgets whose refusals this page re-renders; the fix leaves their counting
  alone.
- [#825](https://github.com/macro-inc/macro-internal/pull/825): logs each email
  sign-in outcome on the same refusal path; the fix keeps those logs.
