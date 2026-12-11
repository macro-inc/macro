---
pr: 947
title: "fix(whatsapp): set linked device OS name to macro-whatsapp"
date: 2026-12-11
area: "whatsapp"
crates:
  - "whatsapp_session_service"
paths:
  - "docs/architecture/whatsapp-linked-devices.md"
  - "services/whatsapp_session_service/src/main.rs"
  - "services/whatsapp_session_service/src/outbound/whatsapp.rs"
  - "services/whatsapp_session_service/src/outbound/whatsapp/test.rs"
severity: user-facing
source: written
---

# fix(whatsapp): set linked device OS name to macro-whatsapp

[#947](https://github.com/macro-inc/macro-internal/pull/947).

## Symptom

When a user checked WhatsApp → Linked devices on their phone to inspect or
unlink their Macro connection, Macro was not listed; the linked device appeared
as `whatsmeow` instead.

## Root cause

`crates/comms/whatsapp/whatsmeow/src/store/clientpayload.rs` defaults
`DeviceProps.os` to `"whatsmeow"` (and version `[0, 1, 0]`) unless
`whatsmeow::store::set_os_info()` is called. `services/whatsapp_session_service`
never called `set_os_info()`, so every pairing registered under the library
default name.

## Fix

Added `configure_device_identity()` in
`services/whatsapp_session_service/src/outbound/whatsapp.rs` calling
`whatsmeow::store::set_os_info("macro-whatsapp", [1, 0, 0])`, invoked at
service startup in `src/main.rs` and in `WhatsmeowConnector::new`. Newly paired
sessions now appear as `macro-whatsapp` under Linked devices (previously paired
devices retain the pairing-time name until re-linked).

## How it was found

User report that Macro did not appear under Linked devices on their phone,
confirmed by code inspection of `clientpayload.rs` and
`services/whatsapp_session_service`.

## Prevention

Added `device_identity_reports_macro_whatsapp_as_os_name` in
`services/whatsapp_session_service/src/outbound/whatsapp/test.rs` asserting
`device_props().os == Some("macro-whatsapp")`, version `(1, 0, 0)`, and
`base_client_payload().user_agent.os_version == Some("1.0.0")`.

## Prior art

None found.
