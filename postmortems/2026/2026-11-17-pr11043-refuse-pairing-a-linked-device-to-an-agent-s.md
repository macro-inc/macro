---
pr: 11043
title: "fix(whatsapp): refuse pairing a linked device to an agent's program"
date: 2026-11-17
area: "whatsapp"
crates:
  - "whatsapp_linked"
paths:
  - "Cargo.lock"
  - "crates/whatsapp_linked/AGENTS.md"
  - "crates/whatsapp_linked/Cargo.toml"
  - "crates/whatsapp_linked/src/inbound/router.rs"
  - "crates/whatsapp_linked/src/inbound/router/test/http.rs"
severity: user-facing
source: enriched
---

# fix(whatsapp): refuse pairing a linked device to an agent's program

[#11043](https://github.com/macro-inc/macro/pull/11043), merged 2026-11-17.

## Symptom

Program execution could initiate or retrieve a linked-device pairing intended for the person who owns the account.

## Root cause

The pairing route group lacked a program-execution restriction for requests using a user session.

## Fix

The WhatsApp linked router adds a layer that rejects program requests to create or retrieve pairing material. The response directs users to complete linking themselves in Settings.

## How it was found

The new regression reproduced the code-mode request being accepted before the change.

## Prevention

`crates/whatsapp_linked/src/inbound/router/test/http.rs` adds `a_program_cannot_pair_a_linked_device` and covers direct user pairing.

## Prior art

None found.
