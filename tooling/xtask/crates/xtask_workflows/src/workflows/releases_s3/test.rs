use serde_yaml::Value;

pub(in crate::workflows) fn assert_publish_job(
    workflow: &str,
    job_id: &str,
    command: &str,
    group: &str,
) -> Value {
    let workflow: Value = serde_yaml::from_str(workflow).expect("workflow YAML");
    let job = &workflow["jobs"][job_id];
    assert_eq!(job["runs-on"].as_str(), Some("ubuntu-latest"));
    assert_eq!(job["concurrency"]["group"].as_str(), Some(group));
    assert_eq!(
        job["concurrency"]["cancel-in-progress"].as_bool(),
        Some(false)
    );

    let permissions = job["permissions"].as_mapping().expect("job permissions");
    assert_eq!(permissions.len(), 2);
    assert_eq!(job["permissions"]["contents"].as_str(), Some("read"));
    assert_eq!(job["permissions"]["id-token"].as_str(), Some("write"));
    let condition = job["if"].as_str().expect("S3 publish gate");
    assert!(
        condition.contains("vars.RELEASES_S3_PUBLISH_ENABLED == 'true'"),
        "{condition}"
    );
    assert!(
        condition.contains("github.repository == 'macro-inc/macro-internal'"),
        "{condition}"
    );
    let (role, environment, reference) = if command == "cef-codecs" {
        (
            "arn:aws:iam::569036502058:role/releases/releases-cef-publish-prod",
            "releases-cef-publish",
            "github.ref == 'refs/heads/main'",
        )
    } else {
        (
            "arn:aws:iam::569036502058:role/releases/releases-publish-prod",
            "releases-publish",
            "startsWith(github.ref, 'refs/tags/v')",
        )
    };
    assert_eq!(job["environment"]["name"].as_str(), Some(environment));
    assert!(condition.contains(reference), "{condition}");
    let steps = job["steps"].as_sequence().expect("S3 publish steps");
    let setup = steps
        .iter()
        .position(|step| step["name"].as_str() == Some("Setup Bun"))
        .expect("Bun setup step");
    assert_eq!(
        steps[setup]["with"]["bun-version-file"].as_str(),
        Some("tooling/releases/package.json")
    );
    assert_eq!(steps[setup]["with"]["no-cache"].as_str(), Some("true"));
    assert_eq!(
        steps[setup + 1]["run"].as_str(),
        Some("bun install --cwd tooling/releases --frozen-lockfile")
    );
    let aws = &steps[setup + 2];
    assert_eq!(aws["name"].as_str(), Some("Assume release publisher role"));
    assert_eq!(aws["with"]["role-to-assume"].as_str(), Some(role));
    assert_eq!(aws["with"]["aws-region"].as_str(), Some("us-east-1"));
    assert_eq!(aws["with"]["role-duration-seconds"].as_str(), Some("3600"));

    let publish = steps.last().expect("publisher step");
    let run = publish["run"].as_str().expect("publisher command");
    assert!(run.starts_with(&format!("bun tooling/releases/src/cli.ts {command} ")));
    assert!(!run.contains("${{"));
    assert_eq!(
        publish["env"]["RELEASES_BUCKET"].as_str(),
        Some("macro-releases-prod")
    );
    if command != "cef-codecs" {
        assert_eq!(
            publish["env"]["RELEASES_DISTRIBUTION_ID"].as_str(),
            Some("${{ vars.RELEASES_CLOUDFRONT_DISTRIBUTION_ID }}")
        );
        assert_eq!(
            publish["env"]["RELEASES_BASE_URL"].as_str(),
            Some("https://releases.macro.com")
        );
    }

    let job_yaml = serde_yaml::to_string(job).expect("serialize S3 publish job");
    assert!(!job_yaml.contains("DOPPLER_TOKEN"), "{job_yaml}");
    assert!(!job_yaml.contains("secrets."), "{job_yaml}");
    workflow
}
