---
pr: 11555
title: "fix(search): bound how many unified searches one caller runs at once"
date: 2026-11-20
area: "search"
crates:
  - "document_storage_service"
  - "sdk"
  - "search_service"
  - "web"
paths:
  - "Cargo.lock"
  - "apps/web/src/lib/service-clients/service-search/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-search/openapi.json"
  - "crates/search_service/AGENTS.md"
  - "crates/search_service/Cargo.toml"
  - "crates/search_service/src/api/context.rs"
  - "crates/search_service/src/api/search/caller.rs"
  - "crates/search_service/src/api/search/simple.rs"
  - "crates/search_service/src/api/search/simple/simple_unified.rs"
  - "crates/search_service/src/api/search/simple/simple_unified/test.rs"
  - "crates/search_service/src/api/search/unified.rs"
  - "crates/search_service/src/domain.rs"
  - "crates/search_service/src/domain/search_lanes.rs"
  - "crates/search_service/src/domain/search_lanes/test.rs"
  - "crates/search_service/src/lib.rs"
  - "packages/sdk/generated/search/types.gen.ts"
  - "packages/sdk/specs/search.json"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/api/context.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(search): bound how many unified searches one caller runs at once

[#11555](https://github.com/macro-inc/macro/pull/11555), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

Unified search had no bound on how many searches one caller runs at once. Agent code-mode programs fan searches out: over three days, the 10% of programs that ran five or more searches at once ran half of all agent searches, and one program ran 74 at once. OpenSearch gives each production node four search threads. During one burst of about ten heavy searches its search queue jumped from near zero to 62, and another user's search took 19.8 s, where the same user's searches minutes earlier took 0.7 and 1.8 s. Searches from the apps and from API keys never had more than two in flight per user.

## Fix

- `search_service::domain::search_lanes::SearchLanes` gives each caller an in-memory lane: a tokio semaphore whose permits `LanePolicy::DEFAULT` sets per lane kind: 3 for a person's app session, 2 for every other caller. Waiting searches take their turns in arrival order. A search still waiting after 20 s (inside a code execution's 30 s life) is refused, and lanes with no holder or waiter are dropped past 1,024 lanes. This follows `agent_egress`'s per-account connected-app lanes (`budgeted_mcp`), minus the pacing and retries, which search does not need.
- The caller (`api::search::caller::search_caller`) is the user id, lowercased, plus who acts:
  - the agent the credential's `agent_id` names (one lane across all its sessions for that user),
  - a routine run with no agent,
  - otherwise the credential's kind: the person's app session, a service searching for them (`Internal`: the AI tools, an agent's native search tools, routine drafting), or an API credential (API key, SDK, MCP).
  So a person's own app searches never wait behind a program's or a service's.
- `perform_unified_search`, behind `/search` and `/search/simple` on both DSS mounts, takes the turn once the request is validated and before it reads anything, and holds it until the hits are back. A malformed request fails at once instead of waiting its turn. Enrichment runs after the turn is released.
- A refused search is `SearchError::Busy`: 429 with `Retry-After: 1`, a message telling the caller to run searches one after another, and the response added to the OpenAPI spec and generated clients.
- The `perform_unified_search` span records `search.lane` (`app`, `service`, `api`, `agent`, `routine`), `search.lane_wait_ms` and `search.lane_outcome` (`immediate`, `queued`, `refused`), so a queued search can be told apart from a slow one, and refusals are filterable.
- DSS builds one `SearchLanes` in `ApiContext`, shared by both search mounts.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
