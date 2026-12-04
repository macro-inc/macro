---
pr: 7944
title: "fix(agents): rotate in-memory session credentials on cross-replica resume"
date: 2026-10-13
area: "agents"
crates:
  - "agent_harness_service"
  - "agent_inmem"
paths:
  - "Cargo.lock"
  - "crates/agent_inmem/src/outbound/manager.rs"
  - "crates/agent_inmem/src/outbound/manager/test.rs"
  - "services/agent_harness_service/Cargo.toml"
  - "services/agent_harness_service/src/containers.rs"
  - "services/agent_harness_service/src/containers/test.rs"
severity: user-facing
source: backfilled
---

# fix(agents): rotate in-memory session credentials on cross-replica resume

[#7944](https://github.com/macro-inc/macro/pull/7944), merged 2026-10-13.

## Symptom

After a harness deploy, in-memory agent sessions get stuck. Every message fails with:

> An error was encountered with your session. Send another message to continue
> `Could not refresh connector tools: Session MCP credential is missing`

Sending another message doesn't help, because each turn fails the same way.

## Root cause

- An in-memory session's raw egress token is kept only in `InMemAgentManager::tokens`, in the memory of the replica that spawned it. The session row stores only the hash.
- When that replica is replaced (a deploy or task cycling), stale-replica recovery marks the session disconnected. The next message resumes it on a replica that never held the token. There, `resumed_mcp_servers` gets `None` from `session_token` and attaches the session with **no** MCP servers.
- Before #7776 that only meant the session lost its connectors without anyone noticing. #7776 added a per-turn connector refresh (`SessionConnectors::servers`) that needs the `macro` server's Bearer credential, so an empty list now fails every turn.

## Fix

`RoutedContainers::resume` for an in-memory session now:

1. **Refuses if another live replica manages the session.** If `management()` reports a `Peer`, it returns `ManagedElsewhere` without touching the credential. That is the error the claim in `attach_session` would return anyway, and rotating first would revoke the token the peer's live agent is using.
2. **Rotates the credential on every resume.** It mints a `SessionToken`, replaces the row's hash with `AgentSessionService::set_egress_token_hash`, and passes the raw token to `InMemAgentManager::attach`. This is what `ClaudeContainerManager::resume` already does. Rotating every time, not only when the process has no token, matters because a session can move to another replica and back while the first one stays up. The token the first replica still holds was revoked by the second replica's rotation, so it must not be reused.

`InMemAgentManager::attach` now releases the pooled MCP sessions of any token it replaces.

After this, `resumed_mcp_servers` restores the full server list as usual. Sessions that are already stuck recover the next time they are resumed. Deploying this fix replaces the replicas, which triggers that resume.

Hexagonal boundary: the change lives in the composition-root container adapter and the in-memory manager. It only uses the session domain service's existing credential-rotation and lease-view methods. No new domain policy, and no outbound-to-outbound imports.

## How it was found

_not recorded_

## Prevention

- `resuming_an_in_process_session_held_elsewhere_rotates_its_credential`: the new hash resolves to the session and the old one doesn't. It fails without the fix.
- `resuming_where_a_revoked_token_is_still_held_does_not_reuse_it`: covers the move A → B → A. Replica A's token after the second resume is not the revoked one, and it resolves to the session.
- `resuming_a_session_a_live_peer_manages_is_refused_without_rotating`: returns `ManagedElsewhere`, and the stored credential is unchanged.
- `attaching_with_a_new_token_releases_the_replaced_one` (manager): releases on a token change, not when the same token is passed again.
- `cargo test -p agent_harness_service` and `cargo test -p agent_inmem outbound::manager` pass, as do `just check` and `cargo clippy -p agent_harness_service -p agent_inmem --all-targets -- -D warnings`.


<div><a href="https://cursor.com/agents/bc-b6c06ff9-b495-47f1-9041-daf6fa01d39d?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-b6c06ff9-b495-47f1-9041-daf6fa01d39d&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
