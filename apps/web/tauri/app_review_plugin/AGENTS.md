# iOS App Store rating prompt

## What it is

Optional bridge that hands a rating request to StoreKit after a successful
action (task completed, channel message sent, email delivered). The web side,
`src/lib/core/mobile/appReview.ts` (from `apps/web`), decides when to ask,
behind the `enable-ios-app-review-prompt` flag.

## Gotchas

- `requestReview` resolves `{requested: false}` only when no scene is in the
  foreground. Apple decides whether a prompt appears (at most three times a
  year, maybe never) and never says, so `app_review_requested` counts asks,
  not prompts seen.
- The 7-day eligibility wait runs from when the app first recorded the
  install, not from the install.
- The email trigger fires when the compose notice learns the server delivered
  the send (`compose-adapter.ts`), after its undo window, not when queued.
  Sends made outside the composer are not counted.
- Older binaries reject the command and the web side stops asking for the
  session, so bridge-only changes use `skip-ios-update`
  ([optional plugins](../../.agents/native/release-compatibility.md#optional-native-plugins-that-do-not-raise-the-floor)).

## Checks

- Rust registration only, from the repo root: `nix develop .#tauri-linux
  --command cargo test --manifest-path apps/web/tauri/Cargo.toml -p
  tauri-plugin-app-review`.
- From `apps/web`: `bun run test src/lib/core/mobile/appReview.test.ts`.
- A debug build on a device or simulator shows the prompt on every request; a
  TestFlight build never does.
