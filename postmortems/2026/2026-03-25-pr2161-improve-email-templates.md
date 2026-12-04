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
source: backfilled
---

# fix: improve email templates

[#2161](https://github.com/macro-inc/macro/pull/2161), merged 2026-03-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Improved styling of email templates.

Added rust paths so that inviter name, email address, and profile picture can be added to the template.

Also included are helpful python scripts for rendering the email templates with test data.

digest:



invite email:



invite email with fallbacks:

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
