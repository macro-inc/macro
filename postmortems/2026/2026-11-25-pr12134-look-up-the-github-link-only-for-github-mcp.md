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
  - "crates/github/src/domain/service/link.rs"
  - "crates/github/src/outbound/pg_github_repo.rs"
  - "services/authentication_service/src/api/internal/github_access_token.rs"
severity: user-facing
source: "written"
---

# fix(agents): look up the GitHub link only for GitHub MCP requests

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#12134](https://github.com/macro-inc/macro/pull/12134), merged 2026-11-25.

## Symptom

MCP calls to unrelated apps triggered a GitHub account lookup.

## Root cause

Egress resolved each destination from the owner's complete connection list, including a GitHub link that called authentication and GitHub.

## Fix

`McpConnectionsService::connections_to` scopes the lookup to sources that can serve the requested app. GitHub link resolution stays on the GitHub path.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
