---
pr: 821
title: "fix(auth): keep Google sign-in when an account removes its own Gmail inbox"
date: 2026-12-10
area: "auth"
crates:
  - "authentication_service"
  - "fusionauth"
paths:
  - "Cargo.lock"
  - "apps/docs/product/email.mdx"
  - "crates/clients/vendors/fusionauth/src/identity_provider/link.rs"
  - "crates/clients/vendors/fusionauth/src/user.rs"
  - "crates/clients/vendors/fusionauth/src/user/get.rs"
  - "crates/clients/vendors/fusionauth/src/user/test.rs"
  - "services/authentication_service/Cargo.toml"
  - "services/authentication_service/src/fetch_and_checksum.rs"
  - "services/authentication_service/src/outbound/google_identity_links.rs"
  - "services/authentication_service/src/rpc.rs"
  - "services/authentication_service/src/rpc/account_links.rs"
  - "services/authentication_service/src/rpc/account_links/test.rs"
  - "services/authentication_service/src/rpc/provider_tokens.rs"
  - "services/authentication_service/src/rpc/provider_tokens/test.rs"
severity: user-facing
source: written
---

# fix(auth): keep Google sign-in when an account removes its own Gmail inbox

[#821](https://github.com/macro-inc/macro-internal/pull/821).

## Symptom

An account that removed its own Gmail inbox and later connected a different Gmail inbox could no longer sign in with Google. FusionAuth's page said "This account is already linked to another user", and the native sign-in sheet just closed. Nothing reached our logs.

## Root cause

The `google_gmail` identity-provider link does two jobs: it holds a mailbox's Gmail grant, and the link for the account's own address is how the account signs in with Google. `remove_identity_link` unlinked whichever link matched the removed inbox, so removing the own inbox deleted the sign-in identity. FusionAuth's `LinkByEmail` strategy re-creates a link at sign-in only while the user holds no other link to that provider. Once another inbox's Google identity was linked to the same user, the sign-in identity could never come back, and FusionAuth refused the login before our reconcile lambda ran.

## Fix

When the removed link is an active user's own address, `remove_identity_link` keeps the link and replaces it with a token-less copy (same Google identity and display name). It runs on a tracked task under the address's lock, like a grant relocation, so a dropped call can't stop it between the unlink and the relink, and after a failed step it links the original back. Every other link, including a deactivated mailbox user's, is still unlinked. The Gmail token lookup treats a token-less link as no grant, so inbox init skips it cleanly instead of failing a refresh. A Google sign-in stores a fresh token on the link, exactly as before.

## How it was found

A customer report that Google sign-in was refused. The production trace of the inbox removal, the link timestamps, and a reproduction against FusionAuth 1.69.4 and on dev confirmed the cause.

## Prevention

The `rpc::account_links` tests fail without the fix: removing the own inbox must relink it without a token, while other inboxes and mailbox users are still unlinked. The `rpc::provider_tokens` test pins a token-less link as no grant. `remove_identity_link`'s doc comment states why the link stays.

## Prior art

- #11453 (`2026-11-19-pr11453-release-the-google-identity-a-refused-gmail.md`) introduced `remove_identity_link` and releases links that refused connects created. It never treated the account's own link as its sign-in.
- #3814 (`2026-06-08-pr3814-remove-link-unlinks-correct-fa-idp-link-for.md`) keyed unlinking by the linked address, the same key this fix compares with the user's email.
- #10793 (`2026-11-14-pr10793-ignore-email-capitalization-when-matching-google.md`): matching ignores capitalization, so the own-address check does too.
- #8411 (`2026-10-22-pr8411-stop-answering-500-for-gmail-links-of-deleted.md`): a deleted user means "already removed", and this fix keeps that.
