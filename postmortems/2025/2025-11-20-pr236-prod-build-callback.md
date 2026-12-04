---
pr: 236
title: "fix(tauri): prod build callback"
date: 2025-11-20
area: "tauri"
crates: []
paths:
  - "js/app/flake.lock"
  - "js/app/flake.nix"
  - "js/app/package.json"
  - "js/app/packages/app/vite.config.ts"
  - "js/app/src-tauri/src/lib.rs"
  - "js/app/src-tauri/tauri.conf.json"
severity: user-facing
source: backfilled
---

# fix(tauri): prod build callback

[#236](https://github.com/macro-inc/macro/pull/236), merged 2025-11-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR fixes an issue with the Tauri prod build not having the correct allowed scheme and subsequently not building the correct auth callback url.

The scheme handler is now firing in the production build but the frontend is not handling it correctly.

NOTE: this PR does not include the vite config changes that we did on the call because those would break the web app build


When running in the prod build you are looking for something like this `NavigatePayload`. The frontend needs to correctly perform the solidjs router navigation when receiving this payload event.

```
2025-11-19T20:26:52.188459Z  INFO dispatch_message{msg=Msg { type: MethodCall, sender: UniqueName(":1.466"), path: ObjectPath("/org/com_macro_dev/SingleInstance"), iface: InterfaceName("org.SingleInstance.DBus"), member: MemberName("ExecuteCallback"), body: Signature("ass"), fds: [] }}:dispatch_method_call{msg=Msg { type: MethodCall, sender: UniqueName(":1.466"), path: ObjectPath("/org/com_macro_dev/SingleInstance"), iface: InterfaceName("org.SingleInstance.DBus"), member: MemberName("ExecuteCallback"), body: Signature("ass"), fds: [] }}:dispatch_method_call_try{msg=Msg { type: MethodCall, sender: UniqueName(":1.466"), path: ObjectPath("/org/com_macro_dev/SingleInstance"), iface: InterfaceName("org.SingleInstance.DBus"), member: MemberName("ExecuteCallback"), body: Signature("ass"), fds: [] }}: src/lib.rs:169: NavigatePayload { path: "/login", query: "session_code=QsJPH85kaXycGBMCtgXxs23p8" }
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
