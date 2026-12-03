use std::collections::{BTreeMap, BTreeSet};

use serde_yaml::Value;

use super::{
    WORKFLOWS,
    runners::{DB_MIGRATOR, JobPriority},
};

#[test]
fn migrator_jobs_do_not_invoke_build_tools() {
    let mut violations = Vec::new();

    for workflow in WORKFLOWS {
        let yaml = (workflow.render_yaml)().expect("workflow renders");
        let root: Value = serde_yaml::from_str(&yaml).expect("workflow parses");

        for (id, job) in root["jobs"].as_mapping().expect("jobs") {
            let runs_on = &job["runs-on"];
            let labels = if runs_on.is_mapping() {
                &runs_on["labels"]
            } else {
                runs_on
            };
            if labels.as_str() != Some(DB_MIGRATOR)
                && !labels.as_sequence().is_some_and(|labels| {
                    labels
                        .iter()
                        .any(|label| label.as_str() == Some(DB_MIGRATOR))
                })
            {
                continue;
            }

            for step in job["steps"].as_sequence().into_iter().flatten() {
                let Some(script) = step["run"].as_str() else {
                    continue;
                };

                // Check literal tool names even inside compound commands or
                // command substitutions. Ignore full-line comments and names
                // such as NIX_CACHE_URL and runtime-nix-cache.
                for line in script
                    .lines()
                    .map(str::trim)
                    .filter(|line| !line.starts_with('#'))
                {
                    let mut words = line.split(|ch: char| {
                        !(ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.'))
                    });
                    if words.any(|word| matches!(word, "cargo" | "rustup" | "nix")) {
                        violations.push(format!(
                            "{} / {} / {}: {line}",
                            workflow.file_name,
                            id.as_str().expect("job id"),
                            step["name"].as_str().unwrap_or("<unnamed step>"),
                        ));
                    }
                }
            }
        }
    }

    assert!(
        violations.is_empty(),
        "{DB_MIGRATOR} run steps must use prebuilt tools:\n{}",
        violations.join("\n")
    );
}

/// The `runs-on` labels of every job in every workflow, by file and job id.
fn runner_labels() -> BTreeMap<&'static str, BTreeMap<String, Vec<String>>> {
    WORKFLOWS
        .iter()
        .map(|workflow| {
            let yaml = (workflow.render_yaml)().expect("workflow renders");
            let root: Value = serde_yaml::from_str(&yaml).expect("workflow parses");
            let jobs = root["jobs"]
                .as_mapping()
                .expect("jobs")
                .iter()
                .map(|(id, job)| {
                    let runs_on = &job["runs-on"];
                    let labels = match runs_on {
                        Value::String(label) => vec![label.clone()],
                        Value::Sequence(labels) => labels
                            .iter()
                            .filter_map(|label| label.as_str().map(str::to_owned))
                            .collect(),
                        _ => Vec::new(),
                    };
                    (id.as_str().expect("job id").to_owned(), labels)
                })
                .collect();
            (workflow.file_name, jobs)
        })
        .collect()
}

const PRIORITY: &str = ";job.priority=";

/// The workflows whose jobs may take a Namespace priority: releases and
/// deploys, and the reusable workflows only they call. Anything else,
/// above all PR CI, stays unprioritized so deploys start ahead of it.
const PRIORITIZED: &[&str] = &[
    "android-apk-on-release.yml",
    "build_agent_daemon_on_tag.yml",
    "build_appimage_on_tag.yml",
    "build_desktop_on_tag.yml",
    "build_web_app.yml",
    "deploy-analytics-proxy-dev.yml",
    "deploy-observability.yml",
    "deploy-pulumi-stack.yml",
    "deploy_ai_editing_worker.yml",
    "deploy_all_services.yml",
    "deploy_cla_worker.yml",
    "deploy_mcp_chatgpt_worker.yml",
    "deploy_sdk_docs.yml",
    "deploy_sync_service.yml",
    "deploy_transcription_agent.yml",
    "deploy_web_app.yml",
    "deploy_website.yml",
    "ios-app-store-publish.yml",
    "release-production.yml",
    "reusable_deploy_service.yml",
];

#[test]
fn only_deploys_and_releases_take_a_priority() {
    let prioritized: BTreeSet<&str> = runner_labels()
        .into_iter()
        .filter(|(_, jobs)| {
            jobs.values()
                .flatten()
                .any(|label| label.contains(PRIORITY))
        })
        .map(|(file, _)| file)
        .collect();
    assert_eq!(prioritized, PRIORITIZED.iter().copied().collect());
}

/// Every workflow a pull request or merge queue runs, with the reusable
/// workflows it calls and the `workflow_run` workflows it starts, must leave
/// its jobs unprioritized.
#[test]
fn pull_request_workflows_take_no_priority() {
    let rendered: BTreeMap<&str, Value> = WORKFLOWS
        .iter()
        .map(|workflow| {
            let yaml = (workflow.render_yaml)().expect("workflow renders");
            (
                workflow.file_name,
                serde_yaml::from_str(&yaml).expect("workflow parses"),
            )
        })
        .collect();
    let calls = |root: &Value| -> Vec<String> {
        root["jobs"]
            .as_mapping()
            .into_iter()
            .flatten()
            .filter_map(|(_, job)| job["uses"].as_str())
            .filter_map(|uses| uses.strip_prefix("./.github/workflows/"))
            .map(str::to_owned)
            .collect()
    };
    let started_by = |root: &Value| -> Vec<String> {
        let Some(name) = root["name"].as_str() else {
            return Vec::new();
        };
        rendered
            .iter()
            .filter(|(_, other)| {
                other["on"]["workflow_run"]["workflows"]
                    .as_sequence()
                    .is_some_and(|names| names.iter().any(|other| other.as_str() == Some(name)))
            })
            .map(|(file, _)| (*file).to_owned())
            .collect()
    };
    let mut pending: Vec<String> = rendered
        .iter()
        .filter(|(_, root)| {
            ["pull_request", "pull_request_target", "merge_group"]
                .iter()
                .any(|event| root["on"].get(*event).is_some())
        })
        .map(|(file, _)| (*file).to_owned())
        .collect();
    assert!(pending.iter().any(|file| file == "pr-ci.yml"));
    let mut seen = BTreeSet::new();
    let labels = runner_labels();
    while let Some(file) = pending.pop() {
        if !seen.insert(file.clone()) {
            continue;
        }
        for (job, job_labels) in &labels[file.as_str()] {
            for label in job_labels {
                assert!(
                    !label.contains(PRIORITY),
                    "{file} / {job} runs on pull requests but has {label}"
                );
            }
        }
        pending.extend(calls(&rendered[file.as_str()]));
        pending.extend(started_by(&rendered[file.as_str()]));
    }
    assert!(seen.contains("android-play-publish.yml"));
}

#[test]
fn deploy_labels_keep_their_cache_tag_and_take_a_priority() {
    let production = format!("{PRIORITY}{}", JobPriority::Production.value());
    let dev = format!("{PRIORITY}{}", JobPriority::Dev.value());
    let by_environment = format!(
        "{PRIORITY}{}",
        JobPriority::for_environment(gh_workflow::expr::typed::input("environment"))
    );
    let labels = runner_labels();
    let label = |file: &str, job: &str| labels[file][job].join(" ");

    assert_eq!(
        label("release-production.yml", "deploy"),
        format!("namespace-profile-linux-mid;overrides.cache-tag=web-ci{production}"),
    );
    assert_eq!(
        label("build_web_app.yml", "build"),
        format!("namespace-profile-linux-mid;overrides.cache-tag=web-ci{by_environment}"),
    );
    assert_eq!(
        label("deploy_web_app.yml", "deploy"),
        format!("namespace-profile-linux-mid;overrides.cache-tag=web-ci{by_environment}"),
    );
    assert_eq!(
        label("deploy-analytics-proxy-dev.yml", "deploy"),
        format!("namespace-profile-linux-small{dev}"),
    );
    for (job, job_labels) in &labels["reusable_deploy_service.yml"] {
        if job_labels != &[DB_MIGRATOR] {
            assert!(
                job_labels
                    .iter()
                    .all(|label| label.ends_with(&by_environment)),
                "reusable_deploy_service.yml / {job}: {job_labels:?}"
            );
        }
    }
}

/// The environment-priority workflows get their tier from the `environment`
/// their callers pass: `prod` from the release, `dev` from the push deploy.
#[test]
fn callers_pass_the_environment_the_priority_reads() {
    let environments = |file: &str| -> Vec<(String, String)> {
        let workflow = WORKFLOWS
            .iter()
            .find(|workflow| workflow.file_name == file)
            .expect("workflow exists");
        let yaml = (workflow.render_yaml)().expect("workflow renders");
        let root: Value = serde_yaml::from_str(&yaml).expect("workflow parses");
        root["jobs"]
            .as_mapping()
            .expect("jobs")
            .values()
            .filter_map(|job| {
                let uses = job["uses"].as_str()?;
                let environment = job["with"]["environment"].as_str()?;
                Some((uses.to_owned(), environment.to_owned()))
            })
            .collect()
    };
    let release = environments("release-production.yml");
    assert!(
        release
            .iter()
            .any(|(uses, _)| uses.ends_with("/build_web_app.yml"))
    );
    assert!(release.iter().all(|(_, environment)| environment == "prod"));
    let push = environments("deploy_on_push.yml");
    assert!(
        push.iter()
            .any(|(uses, _)| uses.ends_with("/deploy_web_app.yml"))
    );
    assert!(push.iter().all(|(_, environment)| environment == "dev"));
}
