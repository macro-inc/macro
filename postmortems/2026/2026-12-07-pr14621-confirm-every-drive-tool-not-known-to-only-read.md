---
pr: 14621
title: "fix(agents): confirm every Drive tool not known to only read"
date: 2026-12-07
area: "agents"
crates:
  - "agent_egress"
paths:
  - "crates/ai/teammates/agent_egress/core/src/approval.rs"
  - "crates/ai/teammates/agent_egress/core/src/approval/test.rs"
severity: user-facing
source: written
---

# fix(agents): confirm every Drive tool not known to only read

[#14621](https://github.com/macro-inc/macro/pull/14621), merged 2026-12-07.

## Symptom

After Google Drive moved onto Google's own Drive MCP server, Drive tools that change a user's data (sharing a file, uploading a revision, replying to or resolving a comment, requesting access) ran in the owner's own agent turn without waiting for their approval.

## Root cause

`OWNER_CONFIRMED_WRITES` listed Drive's writers by the old connector's tool names. The new server's writers had other names, and a tool missing from a list of writes ran unconfirmed.

## Fix

Drive's entry is now a list of its read-only tools: every other tool on `google_drive` waits for the owner, so a tool the vendor adds is confirmed until it is known to only read.

## How it was found

A scheduled check of the connector's live tool list reported the tool set changed; the approval list was read against it.

## Prevention

`only_drives_writes_wait_for_the_owner_in_their_own_turn` pins every current Drive write, every read, and an unknown Drive tool as confirmed. The allowlist shape fails closed on future tool changes.

## Prior art

- [#10263](https://github.com/macro-inc/macro/pull/10263): added owner approval for Drive writes, by the then tool names.
