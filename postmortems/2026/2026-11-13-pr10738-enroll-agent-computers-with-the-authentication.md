---
pr: 10738
title: "fix(computers): enroll agent computers with the authentication service's key"
date: 2026-11-13
area: "computers"
crates:
  - "agent_harness_service"
paths:
  - "services/agent_harness_service/src/computers.rs"
severity: user-facing
source: backfilled
---

# fix(computers): enroll agent computers with the authentication service's key

[#10738](https://github.com/macro-inc/macro/pull/10738), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

An agent teammate's computer never starts on dev (Wolf's "James" sits in Setting up). Create asks authentication-service for the agent part of the enrollment (`POST /internal/team_agent_enrollment/{computer}/{generation}`), and that call sent the harness's own `INTERNAL_API_KEY`. authentication-service checks its own internal key, so it answered InvalidCredentials and every Create attempt failed with `EnrollmentIssueError`.

## Fix

Send `authentication_service_secret_key`, the key the harness's other authentication-service clients (cognition, scheduling) already use.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
