//! Steps shared by the signed Android release builds:
//! [`super::android_play_release`] (the Play App Bundle) and
//! [`super::android_apk_on_release`] (the sideloadable APK). Both build the
//! same production web bundle, so its `VITE_*` environment lives here once.

use gh_workflow::expr::typed::{always, runner};
use gh_workflow::{Run, Step, Use};

use crate::workflows::actions::ActionsUploadArtifact;
use crate::workflows::vars;

/// The package format a release build produces.
#[derive(Clone, Copy)]
pub enum Artifact {
    /// App Bundle, uploaded to Google Play.
    Aab,
    /// ARM64 APK, attached to the production GitHub release for sideloading.
    Apk,
}

/// Install the SDK platform, build tools and NDK the release builds need, and
/// export `JAVA_HOME`, `ANDROID_HOME` and `NDK_HOME`. On GitHub's hosted image
/// it uses the preinstalled JDK 21 and SDK; on a Namespace runner it installs
/// both, taking the JDK from Nix, so it must follow [`super::steps::setup_nix`].
pub fn install_android_sdk() -> Step<Run> {
    Step::new("Install Android SDK components")
        .run(include_str!("scripts/install_android_sdk.sh"))
        .shell("bash")
        .add_env(("CMDLINE_TOOLS_BUILD", "17093898"))
        .add_env((
            "CMDLINE_TOOLS_SHA256",
            "c71a5ad028f8cd0ed744b0876beb0007f93d082a7ba3e215685bb2b6420da9d3",
        ))
        .add_env(("NDK_VERSION", "30.0.16248370"))
}

/// Build the signed release `artifact` with the production web environment.
/// Expects the signing, Firebase, and release config files that the calling
/// workflow's "Prepare version and signing" step provisions.
pub fn build(artifact: Artifact) -> Step<Run> {
    let (name, args) = match artifact {
        Artifact::Aab => (
            "Build production App Bundle",
            ("--aab", "--apk false --aab true"),
        ),
        Artifact::Apk => ("Build production APK", ("--apk", "--apk true --aab false")),
    };
    let script = indoc::indoc! {r#"
        set -euo pipefail
        # Without the key the app silently skips PostHog, so every feature flag
        # reads false. An unset or empty secret must fail the build instead.
        if [[ -z "${VITE_POSTHOG_API_KEY:-}" ]]; then
          echo "VITE_POSTHOG_API_KEY is empty: the POSTHOG_API_KEY secret is unavailable to this run." >&2
          exit 1
        fi
        # The Nix environment is already loaded. Do not reload it in nested
        # bash processes and re-enable its local-development sccache wrapper.
        # This ephemeral runner has no compiler cache/server to reuse.
        unset BASH_ENV
        export RUSTC_WRAPPER=""
        cargo tauri --version
        # Tauri has shipped both switch-only and value-taking APK/AAB flags.
        # Nix and local installations can differ; build only one format with either CLI.
        android_help=$(cargo tauri android build --help)
        artifact_args=(SWITCH_ARGS)
        if [[ "$android_help" == *'--apk <APK>'* ]]; then
          artifact_args=(VALUE_ARGS)
        fi
        just android-build --firebase-config "$RUNNER_TEMP/android-google-services.json" \
          "${artifact_args[@]}" --ci --config "$RUNNER_TEMP/android-release.json" \
          2>&1 | tee "$RUNNER_TEMP/android-build.log"
    "#}
    .replace("SWITCH_ARGS", args.0)
    .replace("VALUE_ARGS", args.1);
    Step::new(name)
        .run(script)
        .shell("bash")
        .working_directory(xtask_paths::repo_dir!("apps/web"))
        .add_env(("VITE_SEGMENT_WRITE_KEY", vars::SEGMENT_WRITE_KEY_PRODUCTION))
        .add_env(("VITE_POSTHOG_API_KEY", vars::POSTHOG_API_KEY))
        .add_env((
            "VITE_OTEL_EXPORTER_URL",
            "https://macro-prox-prod.macroverse.workers.dev/i/otlp/v1/traces",
        ))
        .add_env(("VITE_OTEL_ENV", "prod"))
}

pub fn preserve_build_log() -> Step<Use> {
    ActionsUploadArtifact::new(
        "Preserve Android build log",
        format!("{}/android-build.log", runner().temp()),
    )
    .name("android-build-log")
    .if_no_files_found("ignore")
    .retention_days(7)
    .step()
    .if_condition(always())
}

pub fn remove_signing_material() -> Step<Run> {
    Step::new("Remove signing material")
        .run(indoc::indoc! {r#"
            rm -rf "$RUNNER_TEMP/android-signing" "$RUNNER_TEMP/android-release.json" \
              "$RUNNER_TEMP/android-google-services.json" || true
            rm -f apps/web/tauri/src-tauri/gen/android/keystore.properties || true
        "#})
        .if_condition(always())
        .shell("bash")
}
