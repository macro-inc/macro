---
pr: 8495
title: "fix(agent-preview): support previews across service replicas"
date: 2026-10-21
area: "agent-preview"
crates:
  - "agent_preview"
  - "macro_db_client"
  - "preview_gateway"
paths:
  - ".github/workspace-dep-closures.json"
  - ".sqlx/query-04455fae546abd5184249c59a61c1ad2be4d560a4adac4a0d004132f44b18f88.json"
  - ".sqlx/query-1354719a3c39cdaedf46de1b04c4954320b6c856cf276cf3c59abb8729070758.json"
  - ".sqlx/query-26de51a747278c0bac75b1669aa597edc3af2d53d2db232d70bc2b8576394973.json"
  - ".sqlx/query-330200ce25837c9a74230207af4b829b4a19cc5b3788eb7fd536f7614cde9527.json"
  - ".sqlx/query-3701f586813bcc27accbf5ca99b7419c90d8dd2dd1f7321521dc8103ba0f1291.json"
  - ".sqlx/query-3db7b8992c3757a0690e4884f9dccfe6d8f872ef62527dc67c71d66bae3eebff.json"
  - ".sqlx/query-431c961c9b5d8bef01d07294009b7e914258456b62e0b5eddc6207c09968f82a.json"
  - ".sqlx/query-5152ca9dfd6de8e94283b0ea1eab5fcef68fd7ae018d65ada1fc4423cc311bbe.json"
  - ".sqlx/query-597a5bfc92716f5845e1625ad9a8bdd052203a642f3b36007c5d0979cb359839.json"
  - ".sqlx/query-65ee7c87376a9507949139046dcc5e8ace5a8df2a5522a1498f27aa041b10ba3.json"
  - ".sqlx/query-739cc7a0d123671905e321b4f9938c8f4523fadb112e78dac266b48b24f0ce3e.json"
  - ".sqlx/query-74716feb80aa5209c770d8140cf2406265724282f1aea64fd1f1a3e5ebb0c8a9.json"
  - ".sqlx/query-79aaa29870688d2b4bf939c9bfaa08b4341809ea14117ca95883e4cb78e685e5.json"
  - ".sqlx/query-9521c61a2075b29ea221a0faabf0fd6146da08faf59d3c19f0cf6be79ee19f18.json"
  - ".sqlx/query-a233dedf8cc4e91f184895ae7c160c1246f49994a82ab9be6e0a190175ef50e5.json"
  - ".sqlx/query-a5efbbb69c9e6795a8a591215b1c1aa81f34a08c968e231a909ba6bbc7aaa08a.json"
  - ".sqlx/query-a7054999052994b7c302cdf578ef4d06a197e3935780ba83277828156da09b35.json"
  - ".sqlx/query-b85ab8ec6a412247807346c2d5f937e479c9ec56226ee78436d740504e3cb754.json"
  - ".sqlx/query-c0a02f63a63cb8e555680c53e574e73797bd19b33ce1095571919a3d7612d1d8.json"
  - ".sqlx/query-ceaa13888777814ffe2a79e6364a374092315fbc86d53360c44d2d49df860586.json"
  - ".sqlx/query-cfd93d6c1d0044451cfc2ef8ae33f9b1cfb7d3913c72640eefaafb0d0935aa83.json"
  - ".sqlx/query-d987cb8ff3778728028f0299a66f56a8e6aad6d4188de4acf6c3be9268064bd5.json"
  - ".sqlx/query-e1c0c0f5cd30dcdb1d38d568237b81795c68b1d28347c5a570f95ae07b5fd885.json"
  - ".sqlx/query-e80b48c212bcf934ab22f81403b7b1ef8e45fb7ea52c759330834ddf1ffb6be5.json"
  - ".sqlx/query-f7abfb311e3e36847874750156cc6ce7a9127b72ce38940b5c4c39540776143b.json"
  - "Cargo.lock"
  - "crates/agent_preview/AGENTS.md"
  - "crates/agent_preview/Cargo.toml"
  - "crates/agent_preview/src/domain/ids.rs"
  - "crates/agent_preview/src/domain/mod.rs"
  - "crates/agent_preview/src/domain/ports.rs"
  - "crates/agent_preview/src/domain/service.rs"
  - "crates/agent_preview/src/domain/service/test.rs"
  - "crates/agent_preview/src/domain/storage.rs"
  - "crates/agent_preview/src/inbound/control.rs"
  - "crates/agent_preview/src/inbound/http.rs"
  - "crates/agent_preview/src/inbound/http/test.rs"
  - "crates/agent_preview/src/inbound/mod.rs"
  - "crates/agent_preview/src/inbound/peer.rs"
  - "crates/agent_preview/src/inbound/ssh.rs"
  - "crates/agent_preview/src/inbound/ssh/test.rs"
  - "crates/agent_preview/src/outbound/mod.rs"
  - "crates/agent_preview/src/outbound/peer.rs"
  - "crates/agent_preview/src/outbound/postgres.rs"
  - "crates/agent_preview/src/outbound/postgres/test.rs"
  - "crates/agent_preview/src/testing.rs"
  - "crates/agent_preview/src/testing/repository.rs"
  - "crates/macro_db_client/AGENTS.md"
  - "crates/macro_db_client/migrations/20261021205701_agent_preview_replication.sql"
  - "docs/agent-guide/ai-chat.md"
  - "infra/stacks/preview-gateway/index.ts"
  - "services/preview_gateway/AGENTS.md"
  - "services/preview_gateway/README.md"
  - "services/preview_gateway/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(agent-preview): support previews across service replicas

[#8495](https://github.com/macro-inc/macro/pull/8495), merged 2026-10-21.

## Symptom

_not recorded_

## Root cause

Preview leases, tickets and SSH transports lived in one process. Independently
balanced control, SSH and browser requests therefore failed across replicas,
preventing the preview listeners from sharing the replicated agent harness.

## Fix

Postgres stores preview-specific metadata, credential hashes and replica
heartbeats. The replica accepting SSH atomically consumes its one-use token
and claims that preview. The preview ID fences replacement and late cleanup;
live SSH handles stay local. A dead owner becomes offline rather than moving
its transport to another task.

```text
agent -> create on A -> shared preview metadata
agent -> SSH on B   -> consume token + claim ownership
viewer -> HTTP/WS on A -> one direct TCP hop to B -> reverse SSH -> dev server
control on any replica -> shared metadata and authorization
```

The receiving owner retains the existing origin, ticket, cookie and entity
checks. Peer destinations come only from the server-written replica registry;
forwarding has one hop, bounded admission, bounded bodies and upgrade limits.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
