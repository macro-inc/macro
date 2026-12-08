---
pr: 13873
title: "fix(team_agents): keep a failed invite's agent when its repository can't be deleted"
date: 2026-12-04
area: "team_agents"
crates:
  - "team_agents"
paths:
  - "crates/ai/teammates/team_agents/AGENTS.md"
  - "crates/ai/teammates/team_agents/core/src/service.rs"
  - "crates/ai/teammates/team_agents/core/src/service/test.rs"
  - "postmortems/2026/2026-12-04-pr13873-keep-a-failed-invite-s-agent-when-its-repository-can-t-be-deleted.md"
severity: internal
source: written
---

# fix(team_agents): keep a failed invite's agent when its repository can't be deleted

[#13873](https://github.com/macro-inc/macro/pull/13873), merged 2026-12-04.

## Symptom

A failed agent invite whose git repository delete failed left the repository orphaned. Nothing in Macro referenced it any more, so no removal could delete it later.

## Root cause

`TeamAgentServiceImpl::undo` dropped each cleanup result with `let _ =` and then deleted the account. That delete cascades `agent_repos` and the `team_agents` row, which are the only records linking the agent to its repository and keys.

## Fix

The undo releases keys, the browser network key, the mailbox and the repository first, and stops at the first error. The account stays, listed on its team, so removing the agent (idempotent, repository delete included) finishes the cleanup. The undo span records the outcome.

## How it was found

Code reading (an audit of the teammate backend for swallowed errors).

## Prevention

`a_refused_purchase_whose_repo_cannot_be_deleted_keeps_the_agent_for_removal` fails the repository delete during an undo and expects the account to be kept.

## Prior art

- #12928: made removal finish every step and stay retryable (seat last). This applies the same rule to the invite undo.
- #13852: stopped enrollment recreating a deleted repository. Same area: repository lifetime around a failed or released agent.
