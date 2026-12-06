---
pr: 3747
title: "fix(gmail): broken email links"
date: 2026-06-03
area: "gmail"
crates: []
paths:
  - "js/app/packages/app/component/GmailReauthenticationPrompt.tsx"
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/core/auth/email.ts"
  - "js/app/packages/service-clients/service-auth/client.ts"
  - "js/app/packages/service-clients/service-auth/generated/client.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/gmailLinkStatusResponse.ts"
  - "js/app/packages/service-clients/service-auth/generated/schemas/index.ts"
  - "js/app/packages/service-clients/service-auth/openapi.json"
  - "js/bun.lock"
  - "rust/cloud-storage/.sqlx/query-42175eb671a66713c2bb172aed854b0fd109b0089bbb4951379ea045012ad6f6.json"
  - "rust/cloud-storage/.sqlx/query-5202bbfa20ba1bb7f8f28a42e4e35dd42ea503b82a670c2d648a1889eaf6936e.json"
  - "rust/cloud-storage/authentication_service/src/api/link/github.rs"
  - "rust/cloud-storage/authentication_service/src/api/link/gmail.rs"
  - "rust/cloud-storage/authentication_service/src/api/link/mod.rs"
  - "rust/cloud-storage/authentication_service/src/api/swagger.rs"
  - "rust/cloud-storage/macro_db_client/src/email.rs"
  - "rust/cloud-storage/macro_db_client/src/lib.rs"
severity: user-facing
source: enriched
---

# fix(gmail): broken email links

[#3747](https://github.com/macro-inc/macro/pull/3747), merged 2026-06-03.

## Symptom

An expired Gmail authorization could interrupt email sync without prompting the user to reconnect.

## Root cause

The app did not have an explicit reauthentication state for a broken Gmail link.

## Fix

The authentication service exposes whether the Gmail link requires reauthentication, and the web app consumes that status through the auth client. `GmailReauthenticationPrompt.tsx` prompts the user to reconnect.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
