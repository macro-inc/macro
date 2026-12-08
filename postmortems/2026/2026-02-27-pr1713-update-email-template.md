---
pr: 1713
title: "fix(notif): update email template"
date: 2026-02-27
area: "notif"
crates: []
paths:
  - "rust/cloud-storage/email_formatting/templates/digest.html"
severity: user-facing
source: enriched
---

# fix(notif): update email template

[#1713](https://github.com/macro-inc/macro/pull/1713), merged 2026-02-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Reworked `email_formatting/templates/digest.html` into a full HTML document. It adds viewport settings and Office-specific rendering metadata and updates the digest layout.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
