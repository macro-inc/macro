use super::*;

fn smoke_yaml() -> String {
    desktop_windows_smoke()
        .to_string()
        .expect("smoke workflow should serialize")
}

#[test]
fn smoke_build_is_never_signed_or_published() {
    let yaml = smoke_yaml();
    assert!(yaml.contains("SIGN: 'false'"), "{yaml}");
    assert!(!yaml.contains("id-token"), "{yaml}");
    assert!(!yaml.contains("environment:"), "{yaml}");
    assert!(!yaml.contains("secrets.POSTHOG_API_KEY"), "{yaml}");
    assert!(!yaml.contains("vars.WINDOWS_"), "{yaml}");
}

#[test]
fn smoke_launches_on_a_runner_that_can_start_webview2() {
    let yaml = smoke_yaml();
    assert!(yaml.contains("runs-on: windows-2025"), "{yaml}");
    assert!(yaml.contains("LAUNCH: 'true'"), "{yaml}");
    assert!(
        yaml.contains("EXPECT_SIGNED: ${{ needs.build-windows.outputs.signed }}"),
        "{yaml}"
    );
}

#[test]
fn only_the_smoke_build_opens_devtools() {
    let smoke = smoke_yaml();
    // The frontend job writes the DevTools config; the launch job reads the page.
    assert_eq!(smoke.matches("DEVTOOLS_PORT: '9222'").count(), 2, "{smoke}");
    let release = crate::workflows::build_desktop_on_tag::build_desktop_on_tag()
        .to_string()
        .expect("release workflow should serialize");
    assert!(!release.contains("DEVTOOLS_PORT: "), "{release}");
}

#[test]
fn launch_checks_notifications_under_the_apps_identifier() {
    let config: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../../../apps/web/tauri/src-tauri/tauri.conf.json"
    ))
    .expect("tauri.conf.json should parse");
    assert_eq!(config["identifier"], APP_ID);
    assert!(smoke_yaml().contains(&format!("APP_ID: {APP_ID}")));
}

#[test]
fn launch_checks_the_toast_activator_the_installer_sets() {
    let hooks =
        include_str!("../../../../../../../apps/web/tauri/src-tauri/windows/installer-hooks.nsh");
    assert!(
        hooks.contains(&format!(
            "!define MACRO_TOAST_ACTIVATOR_CLSID \"{TOAST_ACTIVATOR_CLSID}\""
        )),
        "{hooks}"
    );
    assert!(smoke_yaml().contains(TOAST_ACTIVATOR_CLSID));
}

/// The bundler downloads NSIS on a fresh runner, so a dropped download retries
/// the bundle alone instead of failing the release.
#[test]
fn release_retries_bundling_without_rebuilding() {
    let release = crate::workflows::build_desktop_on_tag::build_desktop_on_tag()
        .to_string()
        .expect("release workflow should serialize");
    let build = release
        .find("cargo tauri build --verbose --no-bundle")
        .expect("builds without bundling");
    let bundle = release
        .find("cargo tauri bundle --verbose --bundles nsis")
        .expect("bundles the installer");
    assert!(build < bundle, "{release}");
    assert!(release.contains("for attempt in"), "{release}");
}
