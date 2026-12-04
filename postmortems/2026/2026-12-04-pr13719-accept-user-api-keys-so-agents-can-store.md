---
pr: 13719
title: "fix(static-files): accept user API keys, so agents can store screenshots"
date: 2026-12-04
area: "static-files"
crates:
  - "static_file_service"
  - "macro_authorization"
paths:
  - "services/static_file_service/src/api.rs"
  - "services/static_file_service/src/config.rs"
  - "services/static_file_service/src/api/test.rs"
severity: user-facing
source: written
---

# fix(static-files): accept user API keys, so agents can store screenshots

[#13719](https://github.com/macro-inc/macro/pull/13719), merged YYYY-MM-DD.

## Symptom

An agent teammate's screenshot never reached chat. `images.upload` failed with a 401 when it asked the static file service for a presigned upload URL, so sending a screenshot, and the screenshot on an approval card, both failed.

## Root cause

Agents call Macro with a user API key (through their relay). The static file service built its authorization with `NoUserApiKeyAuthorizer`, because it had no MacroDB pool to look keys up in, so every user API key was `InvalidCredentials`. The screenshot PR (#13563) added `images.upload` and tested it against a stand-in for the static file service, which never exercised the real authorizer.

## Fix

The service opens a small MacroDB pool used only for `PgUserApiKeyAuthorizer`, the same authorizer `convert_service` uses. `DATABASE_URL` is in its Doppler dev config. Prod needs the same value before deploy.

## How it was found

Recording the approval-card demo on a local stack: the teammate's upload got a 401, and the service logged `user api key authorization failed: InvalidCredentials`.

## Prevention

A router test presigns an upload with a user API key stored in MacroDB (200) and refuses an unknown one (401). A service that SDK methods reach with an agent's key needs a real user API key authorizer. The `macro_authorization` crate doc no longer lists this service among those without MacroDB.

## Prior art

- #6067 (user API key authorization) added `PgUserApiKeyAuthorizer` and left services without MacroDB on `NoUserApiKeyAuthorizer`; the static file service was one of them.
- #13542 fixed a teammate reading images through its relay. It covered reads (`/file/{id}`, which needs no key) but not uploads.
