//! `teammates_admin --env prod runtime publish`: release the teammate runtime `main`
//! builds to the catalog, as the `Teammate runtime release` workflow runs
//! it. Straight against the runtime bucket with CI's key (`NIX_CACHE_URL`,
//! the AWS credentials of the process), never through a control plane:
//! releases are build artifacts every environment reads. The use case is
//! `hosted_runtimes_core::runtime_publish`.
//!
//! Without `--bundle` it only plans, before the build: `build=false` in
//! `GITHUB_OUTPUT` when the newest release already has this derivation.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hosted_runtimes_core::runtime_publish::{
    AlreadyReleased, BuiltBundle, BundleManifest, DrvPath, PackageVersion, Plan, Published,
    Publisher, ReleaseSource, Sha256Hex, SourceHistory, SourceSha,
};
use hosted_runtimes_outbound::runtime_release_bucket::S3ReleaseBucket;
use macro_env_var::{env_vars, maybe_env_vars};
use semver::Version;
use serde::Serialize;
use service_urls::TeammateRuntimeBucketUrl;
use service_urls::macro_env::Environment;
use url::Url;

use crate::cli::{Context, Exit, Failure, Outcome};
use crate::confirm;

env_vars! {
    struct NixCacheUrl;
    struct GithubRef;
    struct GithubSha;
    struct GithubRepository;
    struct GhToken;
}

maybe_env_vars! {
    struct GithubOutput;
}

/// The API used for the release workflow's source history.
const GITHUB_API: &str = "https://api.github.com";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// `runtime publish`'s arguments.
#[derive(Debug, clap::Args)]
pub struct PublishArgs {
    /// The checked-out commit (`git rev-parse HEAD`): the workflow's own.
    #[arg(long, value_parser = |value: &str| SourceSha::try_from(value.to_owned()))]
    source: SourceSha,
    /// `.#macro-agent-runtime`'s derivation path (`nix eval --raw
    /// .#macro-agent-runtime.drvPath`).
    #[arg(long, value_parser = |value: &str| DrvPath::try_from(value.to_owned()))]
    drv: DrvPath,
    /// The checkout's template contract (`runtime_template_contract` in
    /// `agent_runtime_pack.sh`).
    #[arg(long, value_parser = |value: &str| Sha256Hex::try_from(value.to_owned()))]
    template_contract: Sha256Hex,
    /// `packages/teammate/package.json`, whose `version` owns major.minor.
    #[arg(long, default_value = "packages/teammate/package.json")]
    package_json: PathBuf,
    /// The built bundle's directory (`runtime.tar.zst`, `runtime.tar`,
    /// `manifest.json`). Left out, only plan.
    #[arg(long)]
    bundle: Option<PathBuf>,
    /// Skip confirmation when publishing a bundle.
    #[arg(long)]
    yes: bool,
}

/// Both deployed environments consume the same release catalog.
struct ReleaseTarget {
    bucket: String,
    region: String,
    endpoint: String,
}

impl ReleaseTarget {
    fn resolve(env: Environment) -> Result<Self, Failure> {
        if !matches!(env, Environment::Production) {
            return Err(Failure::new(
                Exit::Refused,
                rootcause::report!("the shared release catalog requires --env prod"),
            ));
        }

        let url = TeammateRuntimeBucketUrl::default_for_environment(env);
        let url = Url::parse(url.as_str()).map_err(Failure::failed)?;
        let (bucket, endpoint) = url
            .host_str()
            .and_then(|host| host.split_once(".s3."))
            .ok_or_else(|| Failure::failed("invalid runtime release bucket host"))?;
        let region = endpoint
            .strip_suffix(".amazonaws.com")
            .ok_or_else(|| Failure::failed("invalid runtime release bucket region"))?;
        Ok(Self {
            bucket: bucket.to_owned(),
            region: region.to_owned(),
            endpoint: format!("https://s3.{endpoint}"),
        })
    }

    fn verify_cache(&self, cache: &str) -> Outcome {
        let refused = || {
            Failure::new(
                Exit::Refused,
                rootcause::report!(
                    "NIX_CACHE_URL does not name the configured runtime release bucket and region"
                ),
            )
        };
        let cache = Url::parse(cache).map_err(|_| refused())?;
        let mut regions = cache.query_pairs().filter(|(key, _)| key == "region");
        if cache.scheme() != "s3"
            || cache.host_str() != Some(self.bucket.as_str())
            || !matches!(cache.path(), "" | "/")
            || !cache.username().is_empty()
            || cache.password().is_some()
            || cache.port().is_some()
            || cache.fragment().is_some()
            || cache.query_pairs().any(|(key, _)| key == "endpoint")
            || regions.next().is_none_or(|(_, value)| value != self.region)
            || regions.next().is_some()
        {
            return Err(refused());
        }
        Ok(())
    }
}

/// `packages/teammate/package.json`'s `version`.
fn package_version(path: &Path) -> Result<PackageVersion, rootcause::Report> {
    #[derive(serde::Deserialize)]
    struct Package {
        version: String,
    }
    let package: Package = serde_json::from_slice(&std::fs::read(path)?)
        .map_err(|_| rootcause::report!("{} has no \"version\"", path.display()))?;
    PackageVersion::parse(&package.version)
        .map_err(|error| rootcause::report!("{}: {error}", path.display()))
}

/// The bundle `build_runtime_bundle` left in `dir`.
fn built_bundle(dir: &Path) -> Result<BuiltBundle, rootcause::Report> {
    let manifest_bytes = std::fs::read(dir.join("manifest.json"))?;
    let manifest: BundleManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|error| rootcause::report!("manifest.json is not a bundle manifest: {error}"))?;
    Ok(BuiltBundle {
        manifest,
        manifest_bytes,
        archive: dir.join("runtime.tar.zst"),
        tar: dir.join("runtime.tar"),
    })
}

/// `main`'s history from GitHub's compare API.
struct GithubHistory {
    client: reqwest::Client,
    repository: String,
}

#[derive(serde::Deserialize)]
struct Comparison {
    status: CompareStatus,
}

#[derive(serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum CompareStatus {
    Identical,
    Ahead,
    Behind,
    Diverged,
}

impl SourceHistory for GithubHistory {
    #[tracing::instrument(name = "teammate_runtime.publish.compare", skip_all, fields(%ancestor, descendant), err)]
    async fn descends(
        &self,
        ancestor: &SourceSha,
        descendant: &str,
    ) -> Result<bool, Box<dyn std::error::Error + Send + Sync + 'static>> {
        let comparison: Comparison = self
            .client
            .get(format!(
                "{GITHUB_API}/repos/{}/compare/{ancestor}...{descendant}",
                self.repository
            ))
            .header("accept", "application/vnd.github+json")
            .header("user-agent", "teammates_admin")
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(matches!(
            comparison.status,
            CompareStatus::Identical | CompareStatus::Ahead
        ))
    }
}

/// Append `name=value` to the step's outputs, when the run has them.
fn output(name: &str, value: &str) -> Result<(), rootcause::Report> {
    if let Some(path) = GithubOutput::new() {
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(path.as_ref())?;
        writeln!(file, "{name}={value}")?;
    }
    Ok(())
}

/// Run `runtime publish`. Its spans and events go to stderr, the run's log.
pub async fn run(args: PublishArgs, context: Context) -> Outcome {
    let target = ReleaseTarget::resolve(context.env)?;
    target.verify_cache(NixCacheUrl::new().map_err(Failure::failed)?.as_ref())?;
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();
    let github_ref = GithubRef::new().map_err(Failure::failed)?;
    if github_ref.as_ref() != "refs/heads/main" {
        return Err(Failure::new(
            Exit::Refused,
            rootcause::report!("teammate runtime releases are published only from main"),
        ));
    }
    let workflow_sha = GithubSha::new().map_err(Failure::failed)?;
    if args.source.as_str() != workflow_sha.as_ref() {
        return Err(Failure::new(
            Exit::Refused,
            rootcause::report!("the source must match the workflow's commit"),
        ));
    }
    if args.bundle.is_some() {
        confirm::confirmed(
            context.env,
            args.yes,
            &format!(
                "Publish teammate runtime {} to bucket {}",
                args.source, target.bucket
            ),
            args.source.as_str(),
        )?;
    }
    let release = ReleaseSource {
        sha: args.source,
        package: package_version(&args.package_json)?,
        drv: args.drv,
        contract: args.template_contract,
    };
    let mut token = reqwest::header::HeaderValue::from_str(&format!(
        "Bearer {}",
        GhToken::new().map_err(Failure::failed)?.as_ref()
    ))
    .map_err(|_| rootcause::report!("GH_TOKEN is not a header value"))?;
    token.set_sensitive(true);
    let history = GithubHistory {
        client: reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .default_headers(
                [(reqwest::header::AUTHORIZATION, token)]
                    .into_iter()
                    .collect(),
            )
            .build()
            .map_err(Failure::failed)?,
        repository: GithubRepository::new()
            .map_err(Failure::failed)?
            .as_ref()
            .to_owned(),
    };
    let bucket = S3ReleaseBucket::new(target.bucket, target.region, target.endpoint)
        .await
        .map_err(|error| Failure::new(Exit::Refused, rootcause::report!("{error}")))?;
    let publisher = Publisher::new(bucket, history);
    let line = format!(
        "{}.{}",
        release.package.version().major,
        release.package.version().minor
    );
    let (result, human) = match args.bundle {
        None => match publisher.plan(&release).await.map_err(Failure::failed)? {
            Plan::Released { version, reason } => {
                output("build", "false")?;
                let human = format!(
                    "Teammate runtime {} is already the newest release of {line}, {version} ({}); nothing to build",
                    release.sha,
                    <&str>::from(reason)
                );
                (PublishResult::AlreadyReleased { version, reason }, human)
            }
            Plan::Build { version, .. } => {
                output("build", "true")?;
                let human = format!(
                    "Teammate runtime {} would be released as {version}",
                    release.sha
                );
                (PublishResult::Build { version }, human)
            }
        },
        Some(dir) => match publisher
            .publish(&release, &built_bundle(&dir)?)
            .await
            .map_err(Failure::failed)?
        {
            Published::Released { version, reason } => {
                let human = format!(
                    "Teammate runtime {} is already the newest release of {line}, {version} ({}); nothing to publish",
                    release.sha,
                    <&str>::from(reason)
                );
                (PublishResult::AlreadyReleased { version, reason }, human)
            }
            Published::Created { version } => {
                output("version", &version.to_string())?;
                let human = format!("Released teammate runtime {version} from {}", release.sha);
                (PublishResult::Created { version }, human)
            }
        },
    };
    context.print(&result, |_| human)
}

#[derive(Serialize)]
#[serde(tag = "outcome", rename_all = "snake_case")]
enum PublishResult {
    Build {
        version: Version,
    },
    AlreadyReleased {
        version: Version,
        reason: AlreadyReleased,
    },
    Created {
        version: Version,
    },
}

#[cfg(test)]
mod test;
