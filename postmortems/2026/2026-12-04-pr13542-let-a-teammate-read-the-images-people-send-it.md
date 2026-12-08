---
pr: 13542
title: "fix(teammate): let a teammate read the images people send it"
date: 2026-12-04
area: "teammate"
crates:
  - "team_agents"
  - "@macro-inc/sdk"
  - "@macro-inc/teammate"
paths:
  - "crates/team_agents/src/outbound/agent_addresses.rs"
  - "packages/sdk/src/entities/images/namespace.ts"
  - "packages/sdk/src/entities/images/namespace.test.ts"
  - "packages/sdk/src/utils/client.ts"
  - "packages/teammate/behavior/capabilities/chat/attachment-fetch.ts"
  - "packages/teammate/behavior/capabilities/chat/test/attachment.test.ts"
  - "packages/teammate/behavior/context/addresses.ts"
  - "packages/teammate/behavior/context/test/startup.test.ts"
severity: user-facing
source: written
---

# fix(teammate): let a teammate read the images people send it

[#13542](https://github.com/macro-inc/macro/pull/13542), merged 2026-12-04.

## Symptom

A teammate sent a screenshot in a DM said it could not read it. Every
`chat.attachment.view` of a `static/image` failed within a few
milliseconds with `the image could not be fetched (401)`.

## Root cause

A teammate reads attachments in a capability script, whose SDK reaches
Macro through the agent's loopback relay. The image was fetched with a
plain `fetch` of `macro.images.byId(id).url`, which carries no
credential, so the relay refused it (401). Behind that, the relay had no
address for static files at all: enrollment never wrote one, and
`addresses.ts` left `static-files` out, so a keyed request would have
got a 404.

## Fix

Enrollment writes `OVERRIDE_STATIC_FILE_SERVICE_URL` and the teammate
maps it onto the SDK's `static-files` host, which the relay forwards to.
The SDK gains `images.download`, which reads an image with the caller's
credential, and `fetchAttachment` uses it for `static/image`.

## How it was found

A user report, then the dev traces of the teammate's wake: the view span
failed in about 4 ms inside the script's process, and reading the relay
code showed both missing pieces.

## Prevention

`attachment.test.ts` reads an image through the real relay in front of a
static-file stand-in, the way a script's client does; it fails with the
same 401 without the fix. `startup.test.ts` checks the static files
address is mapped from enrollment.

## Prior art

- #12845 added viewing attachments; its tests stubbed the download, so
  the relay was never in the path.
