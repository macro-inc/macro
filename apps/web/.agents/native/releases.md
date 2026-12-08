# iOS releases

Read when a PR changes native code (see [what counts](overview.md#what-counts-as-native-code)), when `iOS Native Check` fails, or when shipping or retrying an App Store release.

Not for changes that keep the native/web contract: read [release compatibility](release-compatibility.md).
Credentials, the Xcode version, and repository setup: read [release setup](release-setup.md).
Android has its own label (`android-update`), gate (`Android Native Check`), and `just android-bump`, with Google Play as the source of truth.

## Release model

- Web bundles ship to installed apps over the air (OTA) through `tauri/macro_bundle_updater_plugin`.
- On iOS, OTA bundles live in a backup-excluded Application Support directory, so storage pressure cannot purge them.
- Startup serves a saved bundle only when every file its completion record lists is present at its size; otherwise it falls back to the embedded bundle and downloads again.
- The updater ignores legacy cache contents.
- Native code reaches users only through the App Store.
- A bundle that depends on new native code must reach only native builds that have it; users on older builds are pushed to update instead of receiving that bundle.
- Apple must approve the matching native build before its PR merges; Apple then holds it until the prod deploy that ships the bundle releases it.
- Generated workflows, a gate job in the web app PR checks, and the checked-in `min-native-build.json` enforce this end to end.
- **DO** keep the iOS app named `macro` and keep its unbadged icon assets in `tauri/src-tauri/gen/apple/Assets.xcassets/AppIcon.appiconset`; the Alpha icon and app-name branding are Android-only.

## The flow for a PR with breaking native changes

### 1. Gate

`iOS Native Check`, a job of the web app PR checks (`.github/workflows/web-app-check-main.yml`), runs whenever CI runs on a PR against `main` (`run-ci` label).
The required `CI gate` status depends on it, so no branch ruleset change is needed.
The release starts only after CI has run on the head.

If the PR touches iOS native code, the gate requires:

- the iOS release numbers bumped relative to `main`, and
- Apple to have **approved** that exact version + build (held for release, or already live).

Until both hold, the check fails and the PR cannot merge.

- Same-repo PRs: the gate keeps one status comment with version/build, current App Store state, next steps, and a workflow link; each gate run refreshes it, and a successful watcher-triggered recheck marks the release verified.
- Infrastructure failures (including an unavailable native-tree hash) are reported as an inability to verify, without instructions to release again, separately from a confirmed release requirement.
- Fork PRs: the check logs carry the status, because their token cannot write comments.

### 2. Bump locally and commit

```bash
cd apps/web && doppler run --project ios-release --config prd -- just ios-bump
```

- Bumps the build number in `tauri/src-tauri/tauri.ios.conf.json`, raises the `ios` floor in `min-native-build.json` to it, and syncs the generated Apple project metadata.
- Bumps the marketing version (`2.0.9` → `2.0.10`) **only if the committed one has already shipped**; a never-released or withdrawn version keeps its string and gets a new build.
- Build number = one above the larger of the committed number and the highest build App Store Connect has seen.
- Doppler supplies the credentials for that lookup: without it, a hand release (Xcode Organizer, `just ios-release`) whose number was never committed would be reused, and the floor derived from it would be wrong.
- Without credentials it still runs, but warns and bumps the version unconditionally; the release workflow re-checks the number against App Store Connect before building and fails with a re-bump instruction on a collision.
- **DON'T** move the bump into CI: a `GITHUB_TOKEN` push never re-triggers required checks, so a CI-pushed bump commit would wedge the PR.

### 3. Add the `ios-update` label once the PR is ready to merge

The `iOS App Store Release` workflow (`.github/workflows/ios-app-store-release.yml`):

- refuses drafts and PRs with failing checks, and waits up to 30 minutes on pending ones;
- doesn't count native checks or either platform's release checks, so a failed or in-flight Android release never holds this one back;
- builds from the PR head on the Namespace macOS runner with Xcode 27.1 ([Xcode version](release-setup.md#xcode-version)) inside the Nix dev shell, like the `ios-preview` label;
- uploads to TestFlight, waits for App Store Connect processing and export compliance, and submits for App Review with release type manual, so approval holds it as "Pending Developer Release" until step 5;
- comments the outcome; a failure comment names the failed step and, for checking steps, quotes the end of its output.

Retry: remove and re-add the label.

- **DO** click **Enable auto-merge** (squash) to merge the moment Apple approves: GitHub merges once `iOS Native Check` passes.
- The workflow can't enable auto-merge itself: that needs a user token, because a merge set up by the Actions token doesn't trigger push-to-`main` workflows such as the dev redeploy.
- The label works only on a mergeable PR: GitHub does not run `pull_request` workflows on a PR that conflicts with `main`.
- `Release Label Check` (`.github/workflows/release-label-check.yml`, `pull_request_target`, which GitHub does run) then comments and removes the label; resolve conflicts and re-add it.
- On a mergeable PR, `Release Label Check` comments that the release started, with the version in flight and a run link.

### 4. Wait for approval

`iOS Release Watch` (`.github/workflows/ios-release-watch.yml`) runs every 30 minutes, for each open PR labeled `ios-update`:

- asks App Store Connect whether Apple approved the version + build at the PR head; if so, re-runs the failed jobs of the PR's latest `PR CI` run and comments;
- also re-runs a failed standalone web workflow run on the same head, even when a newer `PR CI` run passes.

- The gate turns green on its own, and the PR merges if auto-merge is on.
- Re-running the job by hand works too.
- The watcher stops after two automatic re-runs per run, counted by its own PR comments.
- GitHub refuses to re-run runs older than 30 days: after a review that long, add `run-ci` for a fresh run.

### 5. Prod deploy

`.github/workflows/release-production.yml` ships the bundle, then releases the App Store version.

- `just build-prod` reads both floors from `min-native-build.json` into `MIN_NATIVE_BUILD_ANDROID` / `MIN_NATIVE_BUILD_IOS`, so `dist/bundle-manifest.json` carries `minNativeBuilds.ios` = the new build.
- Older native builds stop applying OTA bundles and show the "update from the App Store" prompt (`NativeUpdateRequired`).
- The Android floor is independent (`just android-bump`).
- After the web deploy succeeds, `iOS App Store Publish` (`.github/workflows/ios-app-store-publish.yml`) runs `ios-app-store.mjs publish`, releasing the version + build committed at the deployed commit if it is held.
- A held version whose PR is not in the deploy (approved, not merged) stays held; an already-live one is left alone.
- A failed web deploy skips the publish, so the native build never goes live ahead of its bundle; a failed publish leaves the deploy alone.
- Retry a failed publish: re-run the failed job in the `Deploy Production Release` run, or release the version in App Store Connect.
- A manual dispatch must run from the deployed release tag (**Use workflow from** → the tag) and refuses a branch: `main` may already commit another native PR's held version whose bundle has not deployed.
- The App Store release starts after the web deploy, so older installs can see the update prompt shortly before the App Store offers the update; they keep running their current bundle meanwhile.

## Several native PRs at once

Two PRs bumped from the same `main` get the same version + build, so each uploaded build is stamped with a hash of the native code it was built from (in its TestFlight "What to Test" text).
The checks:

- **Collision** (release workflow, before building):
  - The marketing version must be above the latest App Store release.
  - A build at or above the PR's number with a different stamp (another PR, or a hand release) fails with "re-bump".
  - The PR's own earlier upload (same version, same stamp) is a retry: the release skips the build and goes straight to submit.
- **Up to date** (release workflow, before building and before submitting):
  - The head's native tree must equal the PR merge result's.
  - A head lacking native code `main` gained since branching would pass App Review but never the gate, so the release refuses and lists the native files `main` changed.
  - Fix: merge `main`, bump, re-add the label.
  - With no merge result (conflict, or not computed yet) it compares `main`'s native tree with the PR's branch point: if `main`'s native code hasn't moved, merging can only carry the PR's own, and the release proceeds whatever files conflict.
- **Approval** (the gate):
  - The approved build's stamp must equal the native tree of the PR's **current merge result**, fetched through the API so a job re-run evaluates today's `main`.
  - Native commits pushed after the release, native code that landed on `main` since (merge `main` into the PR), or another PR's build sharing the numbers all fail with "bump and re-release": the floor the merge sets must describe a build that really contains `main`'s native code.
  - Web-only and Android-only commits don't change the hash.
  - Any merge to `main` touching iOS native code while a release is in review (even a `skip-ios-update` one) changes the hash, so that release must be bumped and redone after merging `main`.
- **One version in flight**:
  - App Store Connect allows one iOS version from review until release, so a second PR's `submit` fails naming the blocking version.
  - An approved version stays in flight until the next prod deploy releases it.
  - Once it ships (or is removed in App Store Connect), remove and re-add `ios-update`; the uploaded build is reused.
  - A rejected or abandoned submission blocks everyone until someone removes it from review.

Net effect: native PRs ship through Apple one at a time, each with its own number.
The first to release wins its number, and the others are told to re-bump at the earliest check that can know.
The next native PR can submit only after the prod deploy that releases the previous one.

## Pushing to a PR after the label

The label means "release this and merge it when Apple approves".

- **Web-only commits** need nothing: the native tree is unchanged, the gate stays green, and the reviewed build's embedded bundle is replaced OTA after the merge.
- **Native commits** make the uploaded build stale, and a stale approved build would block the next submission.
- `iOS Release Drift` (`.github/workflows/ios-release-drift.yml`) runs on every push to a labeled PR and, when `apps/web/tauri` changed, cancels any release run still building, withdraws the submission from review (API equivalent of "Remove from Review"), removes `ios-update`, and comments.
- A native push to a PR that conflicts with `main` (no `pull_request` run) is caught by the watcher within half an hour: it compares the in-flight build's stamp with the head's native code and withdraws the same way.
- The release itself refuses to submit if the native tree moved while it was building, on the PR or on `main`.
- To continue: bump (the marketing version stays, the build moves), commit, push, and re-add the label; `submit` takes over the withdrawn version record, so no App Store Connect visit is needed.
- If Apple already approved the stale build, nothing can be withdrawn:
  - It is held, so it never goes live on its own: prod deploy releases only the version + build committed on `main`.
  - It still blocks the next submission, so the comment asks you to remove it in App Store Connect (Developer Reject) before re-adding the label.
  - If the comment says the version is going live instead, ship the follow-up release as soon as possible.

## Manual / TestFlight-only releases

- `just ios-release` does a full local build and TestFlight upload without the Xcode UI, and bumps only the build number.
- Run it from the Nix dev shell; it uses the same toolchain split as `just ios-build` (`scripts/ios-native-env.sh`).
- `doppler run --project ios-release --config prd -- just ios-release` supplies its credentials (`APPLE_API_KEY_ID`, `APPLE_API_ISSUER`, `APPLE_API_PRIVATE_KEY`).
- Without Doppler, set `APPLE_API_KEY=<key id>` and `APPLE_API_ISSUER=<issuer id>` with the `.p8` in `~/.appstoreconnect/private_keys/` or at `APPLE_API_KEY_PATH`.
- **DO** commit the bumped number however you release: the automated flow treats the committed build number as the newest native code, and `just ios-bump` catches an uncommitted one only when it can ask App Store Connect.
- App Store Connect commands: `scripts/ios-app-store.mjs` (`wait-build`, `submit`, `status`, `publish`).
- `submit` holds the approved version for release; `publish` releases only the committed version + build, so a held version whose build number was moved by a hand release must be released from App Store Connect.
- `just ios-build` and `just ios-release` export frontend traces and logs to the production OTLP proxy (`ios_production_telemetry` in `scripts/ios-native-env.sh`); set `VITE_OTEL_EXPORTER_URL` and `VITE_OTEL_ENV` to send them elsewhere.
