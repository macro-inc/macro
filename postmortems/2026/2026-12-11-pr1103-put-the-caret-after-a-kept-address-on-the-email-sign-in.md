---
pr: 1103
title: "fix(mcp-auth): put the caret after a kept address on the email sign-in"
date: 2026-12-11
area: "mcp-auth"
crates:
  - "mcp_auth_proxy_service"
paths:
  - "services/mcp_auth_proxy_service/README.md"
  - "services/mcp_auth_proxy_service/src/inbound/axum_router.rs"
  - "services/mcp_auth_proxy_service/src/inbound/axum_router/test.rs"
  - "services/mcp_auth_proxy_service/templates/email_sign_in.html"
  - "postmortems/2026/2026-12-11-pr1103-put-the-caret-after-a-kept-address-on-the-email-sign-in.md"
severity: user-facing
source: written
---

# fix(mcp-auth): put the caret after a kept address on the email sign-in

[#1103](https://github.com/macro-inc/macro-internal/pull/1103).

## Symptom

After the MCP sign-in refused a code request, the email field came back with
the address kept, but the caret sat before it, so typing at once (fixing a
mistyped domain) put the text in front of the address.

## Root cause

The kept address is the field's `value` and the field is `autofocus`;
Chromium and WebKit focus such a field with the caret at the start. The page
ran no script, so nothing moved it, and an email field has no
`setSelectionRange`.

## Fix

On that page only, a one-line script focuses the field and sets its value
again, which moves the caret to the end. The email step is served under its
own policy, the other broker pages' policy plus that script allowed by its
hash; the first visit still renders no script.

## How it was found

Walking the deployed fix for the kept address on dev at desktop and phone
width: a key typed right after the refusal landed before the address.

## Prevention

`the_caret_goes_after_a_kept_address` requires exactly one script on the
refused page, a policy equal to the other pages' plus that script's hash, and
no script on the first visit. A script edited without its hash fails it.

## Prior art

- [#1033](https://github.com/macro-inc/macro-internal/pull/1033): kept the
  refused address in the field; it left the caret where autofocus put it,
  which this fixes.
