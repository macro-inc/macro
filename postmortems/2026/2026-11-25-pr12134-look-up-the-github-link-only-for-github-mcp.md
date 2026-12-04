---
pr: 12134
title: "fix(agents): look up the GitHub link only for GitHub MCP requests"
date: 2026-11-25
area: "agents"
crates:
  - "agent_egress"
  - "authentication_service"
  - "authentication_service_client"
  - "connectors"
  - "github"
paths:
  - "crates/agent_egress/AGENTS.md"
  - "crates/agent_egress/src/domain/service.rs"
  - "crates/agent_egress/src/outbound/github_tokens.rs"
  - "crates/agent_egress/src/outbound/macro_mcp.rs"
  - "crates/agent_egress/src/outbound/mcp_credentials.rs"
  - "crates/authentication_service_client/src/github_access_token.rs"
  - "crates/connectors/src/domain/models.rs"
  - "crates/connectors/src/domain/resolve.rs"
  - "crates/connectors/src/domain/service.rs"
  - "crates/connectors/src/lib.rs"
  - "crates/connectors/src/outbound/pipedream/api.rs"
  - "crates/github/src/domain/service/link.rs"
  - "crates/github/src/outbound/pg_github_repo.rs"
  - "services/authentication_service/src/api/internal/github_access_token.rs"
severity: user-facing
source: backfilled
---

# fix(agents): look up the GitHub link only for GitHub MCP requests

[#12134](https://github.com/macro-inc/macro/pull/12134), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Every MCP request a sandboxed agent makes, to any app, resolved its destination by listing all of its owner's connections. One of the sources listed is the GitHub account link, and reading it asks the authentication service for the owner's token, which asks GitHub (`GET /user`) whether the token still works. An agent making several requests a second used up its owner's GitHub quota, and `GET /internal/github_access_token` answered 500 for GitHub's throttle because the handler did not map an upstream failure. Over six hours that route answered an error to 391,540 of 579,928 requests.

## Fix

```
before   MCP request to any app ──> every source ──> GitHub link ──> auth service ──> GitHub /user
after    MCP request to GitHub  ──> the same
         MCP request elsewhere  ──> sources that can count for that app (never the link)
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
