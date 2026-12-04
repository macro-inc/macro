---
pr: 9299
title: "fix(auth): clarify identity provider sign-in failures"
date: 2026-11-02
area: "auth"
crates: []
paths:
  - "infra/stacks/fusionauth-instance/README.md"
  - "infra/stacks/fusionauth-instance/constants.ts"
  - "infra/stacks/fusionauth-instance/theme-ids.ts"
  - "infra/stacks/fusionauth-instance/update-theme-message.ts"
severity: internal
source: enriched
---

# fix(auth): clarify identity provider sign-in failures

[#9299](https://github.com/macro-inc/macro/pull/9299), merged 2026-11-02.

## Symptom

The hosted sign-in page showed a generic administrator message after identity-provider validation failed for an additional inbox.

## Root cause

The theme used the default `IdentityProviderValidationException` message, which offered no account-specific recovery guidance.

## Fix

`update-theme-message.ts` prepares a single theme-message update that explains how to sign in with the original email. Applying it uses a JSON Patch check to guard against concurrent edits.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
