//! `teammates_admin runtime publish`: release the teammate runtime `main`
//! builds to the catalog, as the `Teammate runtime release` workflow runs
//! it. Straight against the runtime bucket with CI's key (`NIX_CACHE_URL`,
//! the AWS credentials of the process), never through a control plane:
//! releases are build artifacts every environment reads. The use case is
//! `hosted_runtimes::domain::runtime_publish`.
//!
//! Without `--bundle` it only plans, before the build: `build=false` in
//! `GITHUB_OUTPUT` when the newest release already has this derivation.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hosted_runtimes::domain::runtime_publish::{
    BuiltBundle, BundleManifest, DrvPath, PackageVersion, Plan, Published, Publisher,
    ReleaseSource, Sha256Hex, SourceHistory, SourceSha,
};
use hosted_runtimes::outbound::runtime_release_bucket::S3ReleaseBucket;
use macro_env_var::{env_vars, maybe_env_vars};

env_vars! {
    struct NixCacheUrl;
    struct GithubRef;
    struct GithubSha;
    struct GithubRepository;
    struct GhToken;
}

maybe_env_vars! {
    struct GithubApiUrl;
    struct GithubOutput;
}

/// GitHub's API when the run names none.
const GITHUB_API: &str = "https://api.github.com";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// `runtime publish`'s arguments.
#[derive(Debug, clap::Args)]
pub struct PublishArgs {
    /// The checked-out commit (`git rev-parse HEAD`): the workflow's own.
    #[arg(long)]
    pub source: String,
    /// `.#macro-agent-runtime`'s derivation path (`nix eval --raw
    /// .#macro-agent-runtime.drvPath`).
    #[arg(long)]
    pub drv: String,
    /// The checkout's template contract (`runtime_template_contract` in
    /// `agent_runtime_pack.sh`).
    #[arg(long)]
    pub template_contract: String,
    /// `packages/teammate/package.json`, whose `version` owns major.minor.
    #[arg(long, default_value = "packages/teammate/package.json")]
    pub package_json: PathBuf,
    /// The built bundle's directory (`runtime.tar.zst`, `runtime.tar`,
    /// `manifest.json`). Left out, only plan.
    #[arg(long)]
    pub bundle: Option<PathBuf>,
}

/// `s3://<bucket>?…region=<region>…`, as `NIX_CACHE_URL` names the bucket.
fn bucket_of(url: &str) -> Result<(String, String), rootcause::Report> {
    let refused = || rootcause::report!("NIX_CACHE_URL is not an s3:// URL with a region");
    let rest = url.strip_prefix("s3://").ok_or_else(refused)?;
    let (bucket, query) = rest.split_once('?').ok_or_else(refused)?;
    if bucket.is_empty()
        || !bucket
            .bytes()
            .all(|c| matches!(c, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-'))
    {
        return Err(refused());
    }
    let region = query
        .split('&')
        .find_map(|pair| pair.strip_prefix("region="))
        .filter(|region| {
            !region.is_empty()
                && region
                    .bytes()
                    .all(|c| matches!(c, b'a'..=b'z' | b'0'..=b'9' | b'-'))
        })
        .ok_or_else(refused)?;
    Ok((bucket.to_owned(), region.to_owned()))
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
    api: String,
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
                "{}/repos/{}/compare/{ancestor}...{descendant}",
                self.api, self.repository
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
pub async fn run(args: PublishArgs) -> Result<(), rootcause::Report> {
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();
    let github_ref = GithubRef::new()?;
    if github_ref.as_ref() != "refs/heads/main" {
        return Err(rootcause::report!(
            "teammate runtime releases are published only from main, not {}",
            github_ref.as_ref()
        ));
    }
    let source = SourceSha::try_from(args.source.clone())
        .map_err(|error| rootcause::report!("--source: {error}"))?;
    let workflow_sha = GithubSha::new()?;
    if source.as_str() != workflow_sha.as_ref() {
        return Err(rootcause::report!(
            "checked out {source}, not the workflow's commit {}",
            workflow_sha.as_ref()
        ));
    }
    let release = ReleaseSource {
        sha: source,
        package: package_version(&args.package_json)?,
        drv: DrvPath::try_from(args.drv).map_err(|error| rootcause::report!("--drv: {error}"))?,
        contract: Sha256Hex::try_from(args.template_contract)
            .map_err(|error| rootcause::report!("--template-contract: {error}"))?,
    };
    let (bucket, region) = bucket_of(NixCacheUrl::new()?.as_ref())?;
    let mut token =
        reqwest::header::HeaderValue::from_str(&format!("Bearer {}", GhToken::new()?.as_ref()))
            .map_err(|_| rootcause::report!("GH_TOKEN is not a header value"))?;
    token.set_sensitive(true);
    let history = GithubHistory {
        client: reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .default_headers(
                [(reqwest::header::AUTHORIZATION, token)]
                    .into_iter()
                    .collect(),
            )
            .build()?,
        api: GithubApiUrl::new().map_or_else(
            || GITHUB_API.to_owned(),
            |url| url.as_ref().trim_end_matches('/').to_owned(),
        ),
        repository: GithubRepository::new()?.as_ref().to_owned(),
    };
    let publisher = Publisher::new(S3ReleaseBucket::new(bucket, region).await, history);
    let line = format!(
        "{}.{}",
        release.package.version().major,
        release.package.version().minor
    );
    match args.bundle {
        None => match publisher.plan(&release).await? {
            Plan::Released { version, reason } => {
                println!(
                    "Teammate runtime {} is already the newest release of {line}, {version} ({}); nothing to build",
                    release.sha,
                    <&str>::from(reason)
                );
                output("build", "false")?;
            }
            Plan::Build { version, .. } => {
                println!(
                    "Teammate runtime {} would be released as {version}",
                    release.sha
                );
                output("build", "true")?;
            }
        },
        Some(dir) => match publisher.publish(&release, &built_bundle(&dir)?).await? {
            Published::Released { version, reason } => println!(
                "Teammate runtime {} is already the newest release of {line}, {version} ({}); nothing to publish",
                release.sha,
                <&str>::from(reason)
            ),
            Published::Created { version } => {
                println!("Released teammate runtime {version} from {}", release.sha);
                output("version", &version.to_string())?;
            }
        },
    }
    Ok(())
}

#[cfg(test)]
mod test;
