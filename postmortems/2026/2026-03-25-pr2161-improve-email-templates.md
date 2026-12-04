---
pr: 2161
title: "fix: improve email templates"
date: 2026-03-25
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/email_formatting/preview_digest.py"
  - "rust/cloud-storage/email_formatting/templates/digest.html"
  - "rust/cloud-storage/referral/.sqlx/query-5bb9c628efd6afd6b7858e11b0f470fdaf0bbd407265fabd04e1201cd3754809.json"
  - "rust/cloud-storage/referral/src/domain/ports.rs"
  - "rust/cloud-storage/referral/src/domain/service.rs"
  - "rust/cloud-storage/referral/src/domain/service/test.rs"
  - "rust/cloud-storage/referral/src/outbound/pg_referral_repo.rs"
  - "rust/cloud-storage/referral_invitation/preview_invite.py"
  - "rust/cloud-storage/referral_invitation/src/lib.rs"
  - "rust/cloud-storage/referral_invitation/src/test.rs"
  - "rust/cloud-storage/referral_invitation/templates/invite.html"
severity: user-facing
source: enriched
---

# fix: improve email templates

[#2161](https://github.com/macro-inc/macro/pull/2161), merged 2026-03-25.

## Symptom

Referral invite emails lacked the inviter's name, address, and profile picture.

## Root cause

The referral path did not look up sender profile fields or pass them to the invitation template.

## Fix

`referral/src/domain/service.rs` fetches the sender's name and profile picture and passes those fields with the sender address to the invitation path. The diff updates the invitation and digest templates and adds preview scripts for rendering sample data.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/referral_invitation/src/test.rs` changes invitation test coverage, and `rust/cloud-storage/referral/src/domain/service/test.rs` mocks the sender information lookup.

## Prior art

- [#2059](https://github.com/macro-inc/macro/pull/2059): Earlier update to the email digest template.
