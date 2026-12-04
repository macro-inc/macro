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
source: backfilled
---

# fix(whatsapp): refuse pairing a linked device to an agent's program

[#11043](https://github.com/macro-inc/macro/pull/11043), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

A WhatsApp pairing links a phone to the account for as long as it stays linked, and its QR code or passkey is all a phone needs. A code-mode program could start a pairing and hand the code to someone else. That person's phone would then be linked as a device on the user's account.

## Fix

- A route layer refuses a program with 403. It covers three routes:
  - `POST /whatsapp/connect`
  - `GET /whatsapp/pairing/{id}`, which returns the current QR code
  - `POST /whatsapp/pairing/{id}/passkey`
- A program is a request with the code-mode header, or a credential signed for an agent or a routine run. A credential that does not verify is rejected by the layer.
- The 403 uses the same `{code, message}` body as the router's other errors, and tells the user to connect WhatsApp themselves in Settings.
- `UserOnly` already refused agent-signed JWTs, so the gap this closes is a person's session carrying the code-mode header.
- Cancelling a pairing, the account read and the chat routes are unchanged. The web, mobile and desktop flows send a plain session.

Red/green: `a_program_cannot_pair_a_linked_device` failed on main, where the code-mode header case got 200. It passes now, and a person still connects.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
