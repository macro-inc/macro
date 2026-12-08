# iOS push notifications

Local iOS replacement for the shared notifications plugin: keeps the
`notifications` command namespace and APNs registration API, and delivers
notification taps durably across cold launches and WebView reloads.

## Start here

- `ios/Sources/NotificationsPlugin.swift`: APNs delegate, JS bridge, cover.
- `store/Sources/PendingPushStore/PendingPushStore.swift`: the pending intent,
  expiry, duplicates, account changes, and acknowledgment.
- `src/ios.rs`: command arguments; the web side is
  `../../src/lib/tauri/notification-launch.ts`.

## Gotchas

- Persist only notification ID, recipient ID, and navigation metadata, never
  bodies. The authenticated frontend validates recipient and access;
  `configure_recipient` clears stale intents on logout or account change.
- Store access and UI work stay on the main thread. Sending to a Tauri channel
  is not delivery; only a matching frontend ack consumes the intent.
- Keep only the latest tap: older callbacks and acks can't replace or clear
  it. Unacknowledged intents expire after 24 hours.
- A neutral cover matching the launch screen hides the WebView only while a
  tap is pending, until the destination draws. Only a tap on an active,
  booted app navigates in place; read the app state when the response arrives,
  not after a main-queue hop.
- Never cover on lifecycle changes: the app switcher and system overlays show
  real content. Auth and error screens call `release_notification_cover`
  without consuming the intent; failed delivery keeps it for a new listener.
  A hidden bootstrap never waits for foregrounding.
- Request provisional authorization at launch only while undecided, and never
  prompt from registration; `check_permissions` waits for that request.
  Provisional reports `granted` with `provisional: true`, so the frontend
  still offers the full-alert prompt.
- Gate new frontend commands on `__MACRO_IOS_NOTIFICATION_LAUNCH__` and pass
  `launchAware: true` when watching
  ([handoff compatibility](../../.agents/native/release-compatibility.md#notification-launch-handoff-compatibility)).

## Checks

- `swift test --package-path apps/web/tauri/ios_push_plugin/store`
- `nix develop .#tauri-linux --command cargo check --manifest-path
  apps/web/tauri/Cargo.toml -p tauri-plugin-notifications`
- Device scenarios: [handoff compatibility](../../.agents/native/release-compatibility.md#notification-launch-handoff-compatibility). A `--no-sign` simulator build
  gets no APNs token.
