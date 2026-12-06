---
pr: 14154
title: "fix(teammates): remove agents with the authentication service's own key"
date: 2026-12-05
area: "teammates"
crates:
  - "agent_harness_service"
paths:
  - "services/agent_harness_service/src/agent_removals.rs"
  - "services/agent_harness_service/src/agent_removals/test.rs"
  - "services/agent_harness_service/src/runtime_operations.rs"
severity: internal
source: written
---

# fix(teammates): remove agents with the authentication service's own key

[#14154](https://github.com/macro-inc/macro/pull/14154), merged 2026-12-05.

## Symptom

`teammates_admin --env dev agents remove` exited 8 (`upstream`). The audit recorded the removal as not done, and the agent stayed seated.

## Root cause

`runtime_operations.rs` built `AuthAgentRemovals` with `config.internal_api_key`. authentication_service's `InternalOnly` routes accept only its own key (`AUTHENTICATION_SERVICE_SECRET_KEY` on the harness), so `DELETE /internal/team_agent_removal/...` answered 401.

## Fix

`AuthAgentRemovals::new` now takes `LocalOrRemoteSecret<AuthenticationServiceSecretKey>`, and the harness passes `authentication_service_secret_key`, as the enrollment client does.

## How it was found

The first real removal on dev, made while proving operator removal against a throwaway teammate. The `teammates.admin` span's event read "auth service answered 401 Unauthorized".

## Prevention

The key is typed, so the client can't be given another key. A test checks that it sends authentication_service's key and not `INTERNAL_API_KEY`. The unit tests used a fake `AgentRemovals`, so they never exercised the real client's credential.

## Prior art

- #10738: the harness enrolled computers with the wrong key for authentication_service. Every client that calls authentication_service uses `authentication_service_secret_key`.
- #10206: the harness sent the secret's name rather than its value and got a 401. Check the resolved value.
- #10212: `AUTHENTICATION_SERVICE_SECRET_KEY` is now required. Reuse that field rather than adding an optional one.
