# Release compatibility

Read when a change under `apps/web/tauri` (or a cache command contract) must keep working across mixed bundle and binary versions without raising the native floor.

An OTA bundle can run on an older binary, and a rolled-back bundle can run on a newer one.
A change avoids a floor raise only when both combinations keep working; otherwise follow [releases](releases.md).

## Rules for an additive native change

- **DO** make the new native capability optional: the bundle probes it, or checks a value native exposes, and keeps the old behavior when it's missing ([Tauri IPC](tauri-ipc.md#call-only-commands-every-binary-has)).
- **DO** make new command arguments and result fields optional, so an older bundle that omits them and a newer bundle on an older host both still work.
- **DO** keep durable queue and envelope formats readable by the previous bundle, so rollback can still read queued commands.
- **DO** add a native regression that calls the new binary with the older bundle's argument shape.
- **DON'T** remove a fallback for older binaries until the floor has been raised past them.
- The feature itself still needs a rebuilt native app to reach users; the PR uses `skip-ios-update`, and the next App Store release carries it.

## Non-breaking tauri changes

- For a change that doesn't break the native/web contract (comments, dev-only tooling, desktop-only config, an additive optional plugin), add **`skip-ios-update`** instead of `ios-update`.
- The `Native Check Label` workflow re-runs just the gate job (and the status check depending on it) when that label is added or removed, so the gate passes without a release or a full web suite re-run.
- `Native Check Label` is not a required check: it waits for the web suite run to finish (up to 25 minutes), and the release preconditions ignore it.
- To ship a non-breaking change to the App Store anyway, bump with `just ios-bump --no-min`: it bumps the versions without raising the floor.

## Optional native plugins that do not raise the floor

Each needs a rebuilt native app for the feature itself; older binaries keep working, and the native/web contract stays compatible.

- `layout_plugin`: iPhone Duo navigation with UIKit 27.1 traits.
  - Older binaries keep the bottom dock without invoking a missing command.
- Native reload history and UIKit memory-warning diagnostics: their IPC is optional.
  - OTA-only clients keep frontend reload markers and instance IDs and report missing native coverage explicitly ([reload diagnostics](reload-diagnostics.md)).
- `file_export_plugin`: native file save picker and share sheet.
  - The bundle probes `plugin:file-export|available` and keeps Web Share on older binaries, which reject the probe.
  - Keep that probe until the floor is raised through an iOS release.
- `app_review_plugin`: StoreKit App Store rating prompt.
  - Older binaries reject its `requestReview` command, and the bundle stops asking for the session.

## Notification launch handoff compatibility

- `tauri/ios_push_plugin` exposes `window.__MACRO_IOS_NOTIFICATION_LAUNCH__` at document start.
- Bundles use the durable pending-intent, acknowledgment, and native-cover commands only when that global exists; older binaries keep the legacy push path.
- New watchers pass `launchAware: true`.
- Older bundles omit `launchAware`, so the plugin delivers with the legacy contract and doesn't wait behind a cover for an acknowledgment they cannot send.
- No floor raise; the improved cold-launch handoff still needs the new binary.
- The native cover exists only while a tap is pending.
- Earlier binaries also covered the app whenever it left the foreground (blank in the app switcher and under system overlays) until updated; same web contract, no floor raise.

Test from `apps/web`:

```bash
swift test --package-path tauri/ios_push_plugin/store
```

- That covers the persisted intent and acknowledgment; a simulator build checks the UIKit bridge.
- On a device, verify notification launches after termination and WebContent eviction, ordinary icon resume, auth failures, account switching, rapid successive taps, and that the app stays visible in the app switcher and under Control Center and Notification Center.

## Task dependency recipe compatibility

- The optional cache `taskDependencyRecipe` argument adds reciprocal optimistic replay without changing the mutation request.
- Older native hosts ignore it and use the server's task-state response for settlement-time repair; reciprocal links and Blocked state update after confirmation instead of optimistically.
- Keep the durable source envelope at version 3: its decoder ignores additive fields, so rollback can still read queued commands.
- No floor raise and no native release: use `skip-ios-update`.

## Email Trash restore snapshot compatibility

- The optional `emailTrashRestore` field on the cache enqueue result is additive.
- Older native hosts omit it, so newer bundles keep the pre-Trash read and server-confirmation fallback; older bundles ignore it from newer hosts.
- The mutation request and durable queue format are unchanged.
- No floor raise and no App Store release: use `skip-ios-update`.

## CRM cache command compatibility

- New bundles use `current_authority` and `transition_authority` to observe and retire the cache's session generation.
- Response writes carry the generation captured before their request; a supplied stale generation is rejected under the shared owner lock.
- Reads and watches need no proof or admission claim.
- Older bundles omit the optional `generation` argument; the new native plugin preserves the deployed cache contract for those calls, including writes.
- The native plugin regression exercises the old bundle's argument shape.
- This preserves the older production bundle's command contract on a newer binary during rollback, with one known limitation:
  - Queue inspection removes copied optimistic data from legacy queued `SaveEmailDraft` entries for every caller.
  - Authored command variables remain, but an older bundle may lose its optimistic draft display or recovery data.
  - The minimum native build protects only the reverse combination.
- Older bundles do not gain CRM cache retirement from new native code alone.
- The clear that runs when a member loses CRM access (account-change style) keeps this contract: new bundles work with installed binaries, which keep selective retirement until a store release includes the shared engine change.
- Web workers get the full clear with the bundle.
