---
pr: 2471
title: "fix(analytics): meta ids not forwarded through checkout"
date: 2026-04-09
area: "analytics"
crates: []
paths:
  - "js/app/packages/service-clients/service-auth/client.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/checkoutSessionMetadata.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/checkoutSessionMetadataFbc.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/checkoutSessionMetadataFbp.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/checkoutSessionMetadataGaClientId.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/createCheckoutSessionRequest.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/index.ts"
  - "js/app/packages/service-clients/service-auth/openapi.json"
  - "js/app/packages/service-clients/service-stripe/client.ts"
  - "rust/cloud-storage/authentication_service/src/api/user/stripe.rs"
  - "rust/cloud-storage/authentication_service/src/api/webhooks/user/stripe_webhook.rs"
severity: user-facing
source: enriched
---

# fix(analytics): meta ids not forwarded through checkout

[#2471](https://github.com/macro-inc/macro/pull/2471), merged 2026-04-09.

## Symptom

Checkout did not carry the Meta browser and click IDs through to subscription events.

## Root cause

The checkout clients and `CreateCheckoutSessionRequest` only forwarded a Google
Analytics client ID.

## Fix

`js/app/packages/service-clients/service-stripe/client.ts` reads the Meta IDs and passes
them through the auth client as checkout metadata.
`rust/cloud-storage/authentication_service/src/api/user/stripe.rs` copies those fields
into subscription metadata, and `src/api/webhooks/user/stripe_webhook.rs` reads them for
subscription events.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2254](https://github.com/macro-inc/macro/pull/2254): Also fixes tracking of Stripe subscription events.
