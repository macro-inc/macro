# Release setup

Read when changing the Xcode version, App Store Connect keys, release secrets, or the release workflows' one-time setup.

Not for shipping a release: read [releases](releases.md).

## Xcode version

- Every iOS build compiles with Xcode 27.1 and the iOS 27.1 SDK: the layout plugin calls iOS 27.1 UIKit APIs that older SDKs reject at compile time.
- **DO** build hand releases with Xcode 27.1 too, selected with `xcode-select` or `DEVELOPER_DIR`; `scripts/ios-native-env.sh` honors either.
- CI pins it in `IOS_XCODE_VERSION` (`tooling/xtask/crates/xtask_workflows/src/workflows/steps.rs`).
- The `ios-update` release and the `ios-preview` build run on Namespace's macOS Tahoe slim image (`Runner::MacOsTahoeArm`), which installs several Xcodes side by side.
- Their first step, **Select Xcode 27.1**, selects it with `xcode-select`, sets `DEVELOPER_DIR` for later steps, and fails with the installed list if the image lacks it.
- Inside `nix develop`, `DEVELOPER_DIR` points at Nix's macOS SDK, so the iOS toolchain split reads the `xcode-select` choice instead.

To move to a newer Xcode:

1. Find a Namespace image that ships it (image feed).
2. Change `IOS_XCODE_VERSION`, and the runner if needed.
3. Run `cargo x workflows` to regenerate the workflows.

## Credentials

- The gate and the watcher run `ios-app-store.mjs` from the PR's own merge result with the release's App Manager key on every same-repo PR with native changes, so a collaborator branch could drive App Store Connect with that key.
- Fork PRs get no secrets and fail the gate closed.
- If that matters, give the gate a second, Developer-role key in Doppler: reads suffice for `status`.
- The watcher's `withdraw` and the prod deploy's `publish` need App Manager.

## One-time repository setup

- **Labels**: create `ios-update` and `skip-ios-update`.
- **Branch protection**: nothing; the gate is a job of the web app PR checks, and the already-required `CI gate` fails when it fails.
- **Doppler project `ios-release`, config `prd`**: same shape as `macos-release/prd` (desktop notarization), whose key has only the Developer role and cannot submit for review, hence a separate key.
  - `APPLE_API_KEY_ID`, `APPLE_API_ISSUER`, `APPLE_API_PRIVATE_KEY`: an App Store Connect team API key with the **App Manager** role (Users and Access → Integrations → Team Keys) and the contents of its `AuthKey_<ID>.p8`.
  - Optional `APPLE_DISTRIBUTION_CERTIFICATE_BASE64` / `APPLE_DISTRIBUTION_CERTIFICATE_PASSWORD`: a base64-encoded Apple Distribution `.p12`.
- **GitHub secrets**:
  - `IOS_RELEASE_DOPPLER_TOKEN`: a Doppler service token with read access to `ios-release/prd`, used by the iOS workflows.
  - `POSTHOG_API_KEY` (already present): embedded as `VITE_POSTHOG_API_KEY` in the release build.

## Signing

- Without a distribution certificate, the release relies on Xcode cloud signing through the API key.
- With `APPLE_DISTRIBUTION_CERTIFICATE_BASE64`, the runner imports the identity, and `prepare-signing` downloads (or creates) an App Store provisioning profile for every target, including both extensions, using that certificate.
- Export then uses manual signing, so Xcode doesn't request a cloud certificate.
- The API key needs access to Certificates, Identifiers & Profiles.
- Profiles are reused until expired or invalid; replacing the certificate creates matching profiles on the next run.
- Temporary project and export settings are restored after the build, including on failure.
- For local manual signing, import the `.p12` into Keychain and set `APPLE_DISTRIBUTION_CERTIFICATE_PATH` and its password.
