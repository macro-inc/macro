//! Preview deployment, as the last steps of the `Build` job: the bundle that
//! job already built is the preview. Deploys to
//! `<branch>-<nanoid>-preview.macro.com`, built identically to dev.macro.com
//! (MODE=development, points at dev services).
//!
//! A failed step fails the job: the run exists only to deploy the preview.
//! The deploy steps run only while the run's commit is the PR's head, so a
//! re-run of an older commit never replaces a newer preview.

use gh_workflow::expr::typed::{Flag, StepHandle, StepOutput, Str, github};
use gh_workflow::{Env, Run, Step, Use};

use crate::workflows::actions::AwsActionsConfigureAwsCredentials;
use crate::workflows::vars;

const PREVIEW_BUCKET: &str = "macro-preview-assets-dev";

struct PreviewIdOutputs {
    /// The preview's id, read by the later steps' scripts.
    id: StepOutput<Str>,
}

const PREVIEW_ID: StepHandle<PreviewIdOutputs> = StepHandle::new(
    "preview-id",
    PreviewIdOutputs {
        id: StepOutput::new("preview-id", "id"),
    },
);

struct HeadOutputs {
    /// Whether the run's commit is still the PR's head.
    current: StepOutput<Flag>,
}

const HEAD: StepHandle<HeadOutputs> = StepHandle::new(
    "head",
    HeadOutputs {
        current: StepOutput::new("head", "current"),
    },
);

/// Env for the build step, so the bundle can serve as the preview.
pub fn build_env() -> [Env; 2] {
    [
        Env::new("VITE_SEGMENT_WRITE_KEY", vars::SEGMENT_WRITE_KEY_PRODUCTION),
        Env::new("VITE_POSTHOG_API_KEY", vars::POSTHOG_API_KEY),
    ]
}

/// The head check, then every deploy step, in order, each run only while the
/// run's commit is the PR's head.
pub fn steps() -> (Step<Run>, Step<Use>, Vec<Step<Run>>) {
    let current = || HEAD.outputs.current.read().is_set();
    let credentials = configure_aws_credentials().if_condition(current());
    let rest = vec![
        get_or_create_preview_id(),
        validate_bucket_name(),
        deploy_to_s3(),
        comment_on_pr(),
    ]
    .into_iter()
    .map(|step| {
        step.add_env(("PREVIEW_BUCKET", PREVIEW_BUCKET))
            .if_condition(current())
    })
    .collect();
    (check_head(), credentials, rest)
}

/// Whether the PR still has the run's commit: a newer push has its own run,
/// which deploys it.
fn check_head() -> Step<Run> {
    Step::new("Check the PR still has this commit")
        .run(indoc::indoc! {r#"
            head=$(gh api "repos/$GITHUB_REPOSITORY/pulls/$PR_NUMBER" --jq .head.sha)
            if [[ "$head" == "$HEAD_SHA" ]]; then
              echo "current=true" >> "$GITHUB_OUTPUT"
            else
              echo "::notice::The PR moved on to ${head:0:10}, whose own run deploys it; not deploying ${HEAD_SHA:0:10}"
              echo "current=false" >> "$GITHUB_OUTPUT"
            fi
        "#})
        .id(HEAD.id())
        .add_env(("GH_TOKEN", github().token()))
        .add_env(pr_number_env())
        .add_env(("HEAD_SHA", github().event::<Str>("pull_request.head.sha")))
}

fn configure_aws_credentials() -> Step<Use> {
    AwsActionsConfigureAwsCredentials::new("Configure AWS Credentials", "us-east-1")
        .aws_access_key_id(vars::AWS_ACCESS_KEY)
        .aws_secret_access_key(vars::AWS_SECRET_ACCESS_KEY)
        .step()
}

fn get_or_create_preview_id() -> Step<Run> {
    Step::new("Get or create preview ID")
        .run(indoc::indoc! {r#"
            PREVIEW_ID=$(bun scripts/preview/get-or-create-id.ts \
              --pr "$PR_NUMBER" \
              --repo "$REPOSITORY" \
              --token "$GITHUB_TOKEN" \
              --branch "$BRANCH")
            echo "id=$PREVIEW_ID" >> "$GITHUB_OUTPUT"
            echo "Preview ID: $PREVIEW_ID"
        "#})
        .add_env(Env::new("BRANCH", github().head_ref()))
        .add_env(pr_number_env())
        .add_env(("REPOSITORY", github().repository()))
        .add_env(("GITHUB_TOKEN", vars::GITHUB_TOKEN))
        .id(PREVIEW_ID.id())
        .working_directory(xtask_paths::repo_dir!("apps/web"))
}

fn validate_bucket_name() -> Step<Run> {
    Step::new("Validate bucket name").run(indoc::indoc! {r#"
        if [[ "$PREVIEW_BUCKET" != "macro-preview-assets-dev" ]]; then
          echo "ERROR: PREVIEW_BUCKET must be 'macro-preview-assets-dev'"
          exit 1
        fi
    "#})
}

fn deploy_to_s3() -> Step<Run> {
    Step::new("Deploy to S3")
        .run(indoc::indoc! {r#"
            bun scripts/preview/deploy.ts \
              --preview-id "$PREVIEW_ID" \
              --skip-build
        "#})
        .add_env(preview_id_env())
        .working_directory(xtask_paths::repo_dir!("apps/web"))
}

fn comment_on_pr() -> Step<Run> {
    Step::new("Comment on PR")
        .run(indoc::indoc! {r#"
            bun scripts/preview/post-comment.ts \
              --pr "$PR_NUMBER" \
              --repo "$REPOSITORY" \
              --token "$GITHUB_TOKEN" \
              --preview-id "$PREVIEW_ID" \
              --sha "$SHA"
        "#})
        .add_env(pr_number_env())
        .add_env(("REPOSITORY", github().repository()))
        .add_env(("GITHUB_TOKEN", vars::GITHUB_TOKEN))
        .add_env(preview_id_env())
        .add_env(("SHA", github().sha()))
        .working_directory(xtask_paths::repo_dir!("apps/web"))
}

fn pr_number_env() -> Env {
    Env::new("PR_NUMBER", github().event::<Str>("pull_request.number"))
}

/// The id [`get_or_create_preview_id`] wrote.
fn preview_id_env() -> Env {
    Env::new("PREVIEW_ID", PREVIEW_ID.outputs.id.read())
}
