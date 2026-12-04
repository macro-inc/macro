---
pr: 11038
title: "fix(auth): refuse starting a Google or GitHub link to an agent's program"
date: 2026-11-17
area: "auth"
crates:
  - "authentication_service"
  - "macro_authorization"
paths:
  - "crates/macro_authorization/AGENTS.md"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api.rs"
  - "services/authentication_service/src/api/link.rs"
  - "services/authentication_service/src/api/middleware/mod.rs"
  - "services/authentication_service/src/api/middleware/refuse_program_link.rs"
  - "services/authentication_service/src/api/middleware/refuse_program_link/test.rs"
severity: user-facing
source: backfilled
---

# fix(auth): refuse starting a Google or GitHub link to an agent's program

[#11038](https://github.com/macro-inc/macro/pull/11038), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

`POST /link/gmail` and `POST /link/github` return an OAuth consent URL that any browser can finish. A code-mode program could hand one to someone else. That person's Google or GitHub identity would then be linked to the user's account as a sign-in method: an account takeover.

## Fix

- Both start routes refuse, with 403:
  - a credential signed for an agent or a routine run, or a request with the code-mode header (`macro_authorization::is_program_run`);
  - a bot acting for the user.

  The message tells the user to link the account themselves in Settings.
- A credential that does not verify is rejected by the guard itself, so a failed check cannot let the request through.
- A person's session links as before. The web, desktop and mobile apps call these routes with the person's session. No SDK method or service calls them; they are in the SDK's skipped list.
- Only the two POSTs are layered. Link status, GitHub unlink, Outlook and email providers are unchanged.

Red/green: `a_program_cannot_start_a_sign_in_link` failed on a pass-through stub, where the program got 200. It passes with this change. A person still gets through, and an invalid credential gets 401.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
