//! Shared OIDC job wiring for the standalone S3 release publisher.

use gh_workflow::expr::typed::{Bool, Expr, Str, github};
use gh_workflow::{Concurrency, Environment, Job, Level, Permissions, Run, Step};

use super::actions::{AwsActionsConfigureAwsCredentials, OvenShSetupBun};
use super::{runners, vars};

#[cfg(test)]
pub(super) mod test;

pub(super) enum Product {
    Desktop,
    Macrod,
    Android,
    CefCodecs,
}

impl Product {
    fn command(&self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Macrod => "macrod",
            Self::Android => "android",
            Self::CefCodecs => "cef-codecs",
        }
    }

    pub(super) fn condition(&self) -> Expr<Bool> {
        let reference = if matches!(self, Self::CefCodecs) {
            github().git_ref().eq("refs/heads/main")
        } else {
            github().git_ref().starts_with("refs/tags/v")
        };
        vars::RELEASES_S3_PUBLISH_ENABLED
            .expr()
            .eq("true")
            .and(github().repository().eq(vars::RELEASES_REPOSITORY))
            .and(reference)
    }

    pub(super) fn job(&self) -> Job {
        let (environment, group) = if matches!(self, Self::CefCodecs) {
            ("releases-cef-publish", "releases-s3-cef".to_owned())
        } else {
            (
                "releases-publish",
                format!("releases-s3-{}", self.command()),
            )
        };
        Job::default()
            .name(format!("Publish {} to S3", self.command()))
            .runs_on(runners::GITHUB_LINUX)
            .timeout_minutes(30u32)
            .environment(Environment::default().name(environment))
            .concurrency(Concurrency::new(group).cancel_in_progress(false))
            .permissions(Permissions {
                contents: Some(Level::Read),
                id_token: Some(Level::Write),
                ..Default::default()
            })
    }

    pub(super) fn publish(&self, job: Job, tag: Expr<Str>, artifacts: &str) -> Job {
        let role = if matches!(self, Self::CefCodecs) {
            vars::RELEASES_CEF_PUBLISH_ROLE
        } else {
            vars::RELEASES_PUBLISH_ROLE
        };
        job.add_step(
            OvenShSetupBun::new("Setup Bun")
                .bun_version_file(xtask_paths::repo_file!("tooling/releases/package.json").as_str())
                .no_cache(true)
                .step(),
        )
        .add_step(
            Step::new("Install release publisher dependencies")
                .run("bun install --cwd tooling/releases --frozen-lockfile")
                .shell("bash"),
        )
        .add_step(
            AwsActionsConfigureAwsCredentials::new(
                "Assume release publisher role",
                vars::RELEASES_REGION,
            )
            .role_to_assume(role)
            .role_session_name(format!("releases-{}-{}", self.command(), github().run_id()))
            .role_duration_seconds(3600)
            .step(),
        )
        .add_step(self.run(tag, artifacts))
    }

    fn run(&self, tag: Expr<Str>, artifacts: &str) -> Step<Run> {
        let mut command = format!(
            "bun tooling/releases/src/cli.ts {} \\\n  --tag \"$RELEASE_TAG\" --artifacts-dir \"$ARTIFACTS_DIR\" --bucket \"$RELEASES_BUCKET\"",
            self.command(),
        );
        if !matches!(self, Self::CefCodecs) {
            command.push_str(
                " \\\n  --base-url \"$RELEASES_BASE_URL\" --distribution-id \"$RELEASES_DISTRIBUTION_ID\"",
            );
        }
        if matches!(self, Self::Desktop) {
            command.push_str(" --tauri-config \"$TAURI_CONFIG\"");
        }

        let mut step = Step::new("Run release publisher")
            .run(command)
            .shell("bash")
            .add_env(("RELEASE_TAG", tag))
            .add_env(("ARTIFACTS_DIR", artifacts))
            .add_env(("RELEASES_BUCKET", vars::RELEASES_BUCKET));
        if !matches!(self, Self::CefCodecs) {
            step = step
                .add_env(("RELEASES_BASE_URL", vars::RELEASES_BASE_URL))
                .add_env((
                    "RELEASES_DISTRIBUTION_ID",
                    vars::RELEASES_CLOUDFRONT_DISTRIBUTION_ID,
                ));
        }
        if matches!(self, Self::Desktop) {
            step = step.add_env((
                "TAURI_CONFIG",
                xtask_paths::repo_file!("apps/web/tauri/desktop-cef/tauri.conf.json").as_str(),
            ));
        }
        step
    }
}
