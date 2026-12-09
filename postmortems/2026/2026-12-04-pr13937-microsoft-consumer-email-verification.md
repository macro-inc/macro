---
pr: 13937
title: "fix(auth): accept verified Microsoft consumer identities"
date: 2026-12-04
area: "auth"
crates:
  - "fusionauth-instance-stack"
  - "xtask_local"
  - "ai_billing"
paths:
  - "crates/billing/ai_billing/src/composition.rs"
  - "infra/stacks/fusionauth-instance/templates/reconcile_microsoft_signin.js"
  - "tooling/xtask/crates/xtask_local/src/local/kickstart/test.rs"
severity: user-facing
source: written
---

# fix(auth): accept verified Microsoft consumer identities

[#13937](https://github.com/macro-inc/macro/pull/13937).

## Symptom

A personal Microsoft account whose ID token omits `xms_edov` is rejected by the
hosted sign-in lambda. FusionAuth keeps reconciliation failures on its own page,
so the application's callback recovery path does not run.

## Root cause

The email-linking guard required a positive optional `xms_edov` claim for every
Microsoft account. That correctly rejects unverified organizational addresses,
but does not account for Microsoft's documented policy that MSA email is
domain-owner verified. Consumer tokens do not guarantee this optional claim.
The attribution of a reported sign-in failure to this rejection remains
suspected: no failing production token or corresponding lambda event was read.

## Fix

Allow an absent claim only when the signature-verified ID token identifies the
exact Microsoft consumer tenant and issuer. Continue requiring a token email
that matches UserInfo when supplied. Explicit false, null, and malformed claims
remain rejected. Organizational and guest identities still require `xms_edov`.
Keep issuer discovery and the provider's `emailVerifiedClaim` configuration.

The required backend check also exposed an existing unconditional
`AiStandingReader` import whose only caller is behind `pg-admission`. Gate the
import with the same feature so builds without that feature compile with
warnings denied. This changes no billing behavior.

## How it was found

Code inspection reproduced rejection of a consumer-shaped token without the
optional claim. Microsoft's documented verification policy and consumer discovery
metadata establish the narrow acceptance boundary.

## Prevention

The existing Kickstart test module executes the actual lambda in both its source
and flattened forms. It covers consumer omission, organizational rejection,
issuer and tenant mismatches, explicit negatives, email mismatches, missing
tokens, and preservation of existing profile names.

## Prior art

- [#9880](https://github.com/macro-inc/macro/pull/9880): introduced the
  fail-closed email-linking guard and left consumer-token confirmation open.
- [#12802](https://github.com/macro-inc/macro/pull/12802): allowed consumer login
  origins; origin validation does not address the reconciliation rejection.
- [Microsoft's email verification policy](https://learn.microsoft.com/en-us/entra/identity-platform/reference-breaking-changes#omission-of-email-claims-with-an-unverified-domain-owner)
  identifies MSA email as domain-owner verified.

- [#8748](https://github.com/macro-inc/macro/pull/8748): feature-specific imports
  must use the same gate as their callers; reduced-feature checks catch gaps
  hidden by all-feature builds.
