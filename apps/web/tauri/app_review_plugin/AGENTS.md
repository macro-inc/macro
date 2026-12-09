# iOS App Store rating prompt

## What it is

The iOS app asks for an App Store rating after a successful action (task
completed, channel message sent, email delivered). This optional bridge hands the
request to StoreKit; the web side decides when to ask.

## Start here

- `ios/Sources/AppReviewPlugin.swift`: one `requestReview` command. It resolves
  `{requested: false}` when no scene is in the foreground; Apple decides whether
  a prompt then appears and never reports it.
- `src/lib/core/mobile/appReview.ts` (relative to `apps/web`): eligibility
  (7 days since it first recorded the install, not since the install; 4 days
  of use; 3 successes; 120 days between asks), the
  2-second delay, and the checks that drop an ask while the user is typing, in
  a dialog or menu, in a call or upload, or outside the app. Gated by the
  `enable-ios-app-review-prompt` PostHog flag; each ask sends PostHog
  `app_review_requested` and a `app_review.request` span with its outcome.

## Checks

- From the repo root: `nix develop .#tauri-linux --command cargo test
  --manifest-path apps/web/tauri/Cargo.toml -p tauri-plugin-app-review` (Rust
  registration only).
- From `apps/web`: `bunx vitest run src/lib/core/mobile/appReview.test.ts`.
- On a device or simulator, a debug build shows the prompt on every request; a
  TestFlight build never shows it.

## Gotchas

- Older binaries reject the command; the web side then stops asking for the
  session. Changes that keep the bridge additive use `skip-ios-update` and
  leave the native floor alone; the prompt reaches users with the next iOS
  release.
- The email trigger fires when the compose notice learns the server delivered
  the send (`compose-adapter.ts`), after its undo window, not when it is
  queued. Sends made outside the composer are not counted.
- Apple shows the prompt at most three times a year per device and may show
  nothing, so `app_review_requested` counts asks, not prompts seen.
