---
pr: 4398
title: "fix(email): fix top padding"
date: 2026-06-30
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/Email.tsx"
severity: user-facing
source: enriched
---

# fix(email): fix top padding

[#4398](https://github.com/macro-inc/macro/pull/4398), merged 2026-06-30.

## Symptom

The email view had excess top padding.

## Root cause

`EmailContent` combined a `pt-12` outer wrapper with a nested height-and-margin spacer.

## Fix

Replace both wrappers with an `h-12` spacer in `Email.tsx`. This removes the extra nested vertical spacing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
