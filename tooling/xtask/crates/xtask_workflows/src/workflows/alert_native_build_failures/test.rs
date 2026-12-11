use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use super::{DESKTOP_WORKFLOW, RELEASE_PRODUCTION_WORKFLOW, WATCHED_WORKFLOWS};
use crate::workflows::{
    android_apk_on_release, android_play_publish, android_play_release, build_desktop_on_tag,
    ios_app_store_publish, ios_app_store_release, publish_android_play, release_production,
};

const SCRIPT: &str = include_str!("../scripts/alert_native_build_failures.sh");

/// `workflow_run` matches workflows by name, so a renamed workflow would
/// silently stop alerting.
#[test]
fn watches_every_native_release_workflow_by_its_exact_name() {
    let names: Vec<String> = [
        build_desktop_on_tag::build_desktop_on_tag(),
        android_apk_on_release::android_apk_on_release(),
        android_play_release::android_play_release(),
        android_play_publish::android_play_publish(),
        publish_android_play::publish_android_play(),
        ios_app_store_release::ios_app_store_release(),
        ios_app_store_publish::ios_app_store_publish(),
        release_production::release_production(),
    ]
    .into_iter()
    .map(|workflow| workflow.name.expect("watched workflows are named"))
    .collect();
    let mut watched: Vec<&str> = WATCHED_WORKFLOWS.to_vec();
    let mut expected: Vec<&str> = names.iter().map(String::as_str).collect();
    watched.sort_unstable();
    expected.sort_unstable();
    assert_eq!(watched, expected);

    let yaml = crate::workflows::render_gh_workflow(super::alert_native_build_failures)()
        .expect("render the alert workflow");
    for name in WATCHED_WORKFLOWS {
        assert!(
            yaml.contains(&format!("      - {name}\n")),
            "{name}:\n{yaml}"
        );
    }
    assert!(
        yaml.contains("github.event.workflow_run.head_repository.full_name == github.repository"),
        "{yaml}"
    );
}

#[test]
fn the_script_names_the_special_cased_workflows_and_jobs() {
    for name in [
        DESKTOP_WORKFLOW,
        RELEASE_PRODUCTION_WORKFLOW,
        release_production::PUBLISH_IOS_JOB_NAME,
    ] {
        assert!(SCRIPT.contains(&format!("\"{name}")), "{name}");
    }
}

/// Runs the script for a `workflow` run that concluded `conclusion` with
/// `jobs` (name, conclusion) and returns the message it posted, if any.
fn posted(workflow: &str, conclusion: &str, jobs: &[(&str, &str)]) -> Option<String> {
    let temp = tempfile::tempdir().expect("fixture directory");
    let bin = temp.path().join("bin");
    fs::create_dir(&bin).expect("mock command directory");
    let jobs = serde_json::json!({
        "jobs": jobs
            .iter()
            .map(|(name, conclusion)| serde_json::json!({"name": name, "conclusion": conclusion}))
            .collect::<Vec<_>>()
    });
    fs::write(temp.path().join("jobs.json"), jobs.to_string()).expect("jobs fixture");
    write_command(
        &bin,
        "gh",
        "#!/usr/bin/env bash\ncase \"$*\" in\n  *'/jobs?'*) cat \"$FIXTURE/jobs.json\" ;;\n  *) echo '{\"workflow_runs\": []}' ;;\nesac\n",
    );
    write_command(
        &bin,
        "curl",
        "#!/usr/bin/env bash\ncat > \"$FIXTURE/posted.json\"\n",
    );
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let output = Command::new("bash")
        .arg("-c")
        .arg(SCRIPT)
        .env_remove("BASH_ENV")
        .env("PATH", path)
        .env("FIXTURE", temp.path())
        .env("GITHUB_REPOSITORY", "owner/repo")
        .env("GH_TOKEN", "token")
        .env("SOURCE_RUN_ID", "42")
        .env("SOURCE_WORKFLOW", workflow)
        .env("SOURCE_WORKFLOW_ID", "7")
        .env("SOURCE_CONCLUSION", conclusion)
        .env("SOURCE_REF", "v1.2.3")
        .env("MACRO_WEBHOOK_URL", "https://alerts.invalid/hook")
        .env("MACRO_BOT_TOKEN", "bot-token")
        .output()
        .expect("run the alert script");
    assert!(
        output.status.success(),
        "alert script failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let posted = fs::read_to_string(temp.path().join("posted.json")).ok()?;
    let posted: serde_json::Value = serde_json::from_str(&posted).expect("posted JSON");
    Some(posted["content"].as_str().expect("content").to_owned())
}

fn write_command(bin: &Path, name: &str, contents: &str) {
    let path = bin.join(name);
    fs::write(&path, contents).expect("mock command");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("executable mock");
}

#[test]
fn a_failed_android_or_ios_release_job_posts() {
    for (workflow, job) in [
        ("Android APK on Release", "Attach the APK to the release"),
        ("Android Play Release", "Android Play Release"),
        ("Android Play Publish", "Check the release request"),
        (
            "Publish Android to Google Play",
            "Upload to internal testing",
        ),
        ("iOS App Store Release", "iOS App Store Release"),
        (
            "iOS App Store Publish",
            "Release the approved iOS version on the App Store",
        ),
    ] {
        let message = posted(
            workflow,
            "failure",
            &[(job, "failure"), ("Skipped job", "skipped")],
        )
        .unwrap_or_else(|| panic!("{workflow} posted nothing"));
        assert!(
            message.starts_with(&format!(
                "🚨 {workflow} failed on v1.2.3. Failed jobs: {job}. https://github.com/owner/repo/actions/runs/42"
            )),
            "{message}"
        );
    }
}

#[test]
fn a_production_release_posts_only_for_its_ios_publish() {
    assert_eq!(
        posted(
            RELEASE_PRODUCTION_WORKFLOW,
            "failure",
            &[("Deploy Web App", "failure")]
        ),
        None
    );

    let job = format!(
        "{} / Release the approved iOS version on the App Store",
        release_production::PUBLISH_IOS_JOB_NAME
    );
    let message = posted(
        RELEASE_PRODUCTION_WORKFLOW,
        "failure",
        &[(job.as_str(), "failure"), ("Deploy Web App", "failure")],
    )
    .expect("the iOS publish failure posts");
    assert!(
        message.contains(&format!("Failed jobs: {job}. ")),
        "{message}"
    );
}

#[test]
fn a_cancelled_desktop_job_posts() {
    let message = posted(
        DESKTOP_WORKFLOW,
        "cancelled",
        &[("Build macOS DMG", "cancelled")],
    )
    .expect("a cancelled desktop run with no newer run posts");
    assert!(
        message.starts_with(
            "🚨 Build Desktop on Tag was cancelled on v1.2.3. Failed jobs: Build macOS DMG."
        ),
        "{message}"
    );
}
