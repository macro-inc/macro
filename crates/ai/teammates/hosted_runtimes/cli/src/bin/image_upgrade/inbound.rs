use std::{
    collections::HashMap,
    ffi::OsString,
    io::{BufRead, Write},
    num::NonZeroU64,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};

use clap::{Args, Parser, Subcommand, ValueEnum};
use hosted_runtimes_core::{
    ids::ComputerId,
    image_upgrade::{
        ComputerUpgrade, ComputerUpgradeState, ImageSource, ImageUpgrade, ImageUpgrades,
        ImageVersion, NewImageUpgrade, UpgradeId, UpgradeState, is_finished,
    },
    operator::start_image_upgrade,
};
use rootcause::{Report, report};
use serde::{Deserialize, Serialize};
use url::Url;
use uuid::Uuid;

use super::database;

#[derive(Clone, Copy, ValueEnum)]
enum Environment {
    Dev,
}

#[derive(Parser)]
#[command(about = "Start or monitor a dev image upgrade")]
pub(super) struct Cli {
    /// Approve the write without prompting.
    #[arg(long, global = true)]
    yes: bool,
    /// Print one JSON result followed by a newline.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Record an upgrade and print its ID.
    Start {
        #[command(flatten)]
        target: Target,
        #[command(flatten)]
        start: StartArgs,
    },
    /// Wait for the upgrade and show changes on stderr.
    Wait {
        #[command(flatten)]
        target: Target,
        #[arg(long, value_parser = parse_upgrade_id)]
        upgrade_id: UpgradeId,
        #[arg(long, default_value_t = 180)]
        timeout_minutes: u32,
    },
}

#[derive(Args)]
struct Target {
    #[arg(long, visible_alias = "env", value_enum)]
    environment: Environment,
    /// File containing a PostgreSQL URL for the dev RDS primary.
    #[arg(long)]
    database_url_file: PathBuf,
}

#[derive(Args)]
struct StartArgs {
    /// Image build manifest JSON.
    #[arg(long)]
    manifest: PathBuf,
    /// Computer IDs, comma-separated, in rollout order.
    #[arg(
        long,
        value_delimiter = ',',
        required_unless_present = "every_agent_computer"
    )]
    computers: Vec<ComputerId>,
    /// Move every agent computer in dev, oldest first.
    #[arg(long, conflicts_with = "computers")]
    every_agent_computer: bool,
    #[arg(long, default_value_t = 1)]
    batch_size: u8,
    #[arg(long, default_value_t = 30)]
    idle_wait_minutes: u32,
    #[arg(long, default_value_t = 10)]
    reconnect_timeout_minutes: u32,
    /// HTTPS GitHub Actions run URL.
    #[arg(long, value_parser = parse_workflow_run)]
    created_by: Url,
}

fn parse_upgrade_id(value: &str) -> Result<UpgradeId, uuid::Error> {
    value.parse::<Uuid>().map(UpgradeId::new)
}

fn parse_workflow_run(value: &str) -> Result<Url, Report> {
    let invalid = || report!("expected a GitHub Actions run URL");
    let url = Url::parse(value).map_err(|_| invalid())?;
    let path: Vec<_> = url.path_segments().ok_or_else(invalid)?.collect();
    if url.scheme() == "https"
        && url.host_str() == Some("github.com")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && matches!(path.as_slice(), [owner, repo, "actions", "runs", id]
            if !owner.is_empty() && !repo.is_empty() && id.parse::<NonZeroU64>().is_ok())
    {
        Ok(url)
    } else {
        Err(invalid())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    image: ImageVersion,
    sources: Vec<ImageSource>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Success,
    Failure,
    ArgumentError,
    Refused,
}

impl From<Outcome> for ExitCode {
    fn from(value: Outcome) -> Self {
        ExitCode::from(match value {
            Outcome::Success => 0,
            Outcome::Failure => 1,
            Outcome::ArgumentError => 2,
            Outcome::Refused => 3,
        })
    }
}

pub(super) async fn run(
    cli: Cli,
    env: impl IntoIterator<Item = OsString>,
    interactive: bool,
    input: &mut impl BufRead,
    output: &mut impl Write,
    diagnostics: &mut impl Write,
) -> Outcome {
    let result = async {
        database::check_process_overrides(env)?;
        let target = match &cli.command {
            Command::Start { target, .. } | Command::Wait { target, .. } => target,
        };
        let instance = match target.environment {
            Environment::Dev => "macro-db-dev",
        };
        let options = database::load_options(&target.database_url_file, instance)?;

        match cli.command {
            Command::Start { start, .. } => {
                let manifest = load_manifest(&start.manifest)?;
                if !cli.yes
                    && !confirm(
                        &start,
                        &manifest,
                        options.get_host(),
                        interactive,
                        input,
                        diagnostics,
                    )?
                {
                    writeln!(diagnostics, "image upgrade start refused")?;
                    return Ok(Outcome::Refused);
                }
                let repo = database::connect(options).await?;
                dispatch_start(&repo, start, manifest, cli.json, output, diagnostics).await
            }
            Command::Wait {
                upgrade_id,
                timeout_minutes,
                ..
            } => {
                let repo = database::connect(options).await?;
                wait(
                    &repo,
                    upgrade_id,
                    timeout_minutes,
                    cli.json,
                    output,
                    diagnostics,
                )
                .await
            }
        }
    }
    .await;

    match result {
        Ok(outcome) => outcome,
        Err(error) => {
            let _ = writeln!(diagnostics, "error: {error}");
            Outcome::Failure
        }
    }
}

fn load_manifest(path: &Path) -> Result<Manifest, Report> {
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}

fn confirm(
    start: &StartArgs,
    manifest: &Manifest,
    host: &str,
    interactive: bool,
    input: &mut impl BufRead,
    diagnostics: &mut impl Write,
) -> std::io::Result<bool> {
    if !interactive {
        writeln!(
            diagnostics,
            "start requires a terminal on stdin and stderr or --yes"
        )?;
        return Ok(false);
    }

    writeln!(
        diagnostics,
        "Start image upgrade in dev on {host}\nManifest: {:?} ({})",
        start.manifest, manifest.image
    )?;
    if start.every_agent_computer {
        writeln!(diagnostics, "Computers: every agent computer in dev")?;
    } else {
        writeln!(diagnostics, "Computers:")?;
        for computer in &start.computers {
            writeln!(diagnostics, "  {computer}")?;
        }
    }
    write!(diagnostics, "Start rollout? [y/N] ")?;
    diagnostics.flush()?;

    let mut answer = String::new();
    input.read_line(&mut answer)?;
    let response = answer.trim();
    Ok(answer.ends_with('\n')
        && (response.eq_ignore_ascii_case("y") || response.eq_ignore_ascii_case("yes")))
}

#[derive(Serialize)]
struct StartResult {
    upgrade_id: UpgradeId,
}

async fn dispatch_start(
    repo: &impl ImageUpgrades,
    start: StartArgs,
    manifest: Manifest,
    json: bool,
    output: &mut impl Write,
    diagnostics: &mut impl Write,
) -> Result<Outcome, Report> {
    let computers = if start.every_agent_computer {
        let every = repo
            .agent_computers()
            .await
            .map_err(|_| report!("could not list agent computers"))?;
        if every.is_empty() {
            writeln!(
                diagnostics,
                "no agent computer to move: staging the image only"
            )?;
        }
        every
    } else {
        start.computers
    };
    let request = NewImageUpgrade {
        image: manifest.image,
        sources: manifest.sources,
        computers,
        batch_size: start.batch_size,
        idle_wait: chrono::Duration::minutes(i64::from(start.idle_wait_minutes)),
        reconnect_timeout: chrono::Duration::minutes(i64::from(start.reconnect_timeout_minutes)),
        created_by: start.created_by.to_string(),
    };
    match start_image_upgrade(repo, &request, chrono::Utc::now())
        .await
        .map_err(|_| report!("could not record the image upgrade"))?
    {
        Ok(upgrade) => {
            if json {
                write_json(
                    output,
                    &StartResult {
                        upgrade_id: upgrade.id,
                    },
                )?;
            } else {
                writeln!(output, "{}", upgrade.id)?;
            }
            output.flush()?;
            let _ = writeln!(
                diagnostics,
                "started image upgrade {} of {} on {} computers",
                upgrade.id,
                upgrade.image,
                request.computers.len()
            );
            Ok(Outcome::Success)
        }
        Err(refused) => {
            writeln!(diagnostics, "the upgrade cannot start: {refused}")?;
            Ok(Outcome::Refused)
        }
    }
}

async fn wait(
    repo: &impl ImageUpgrades,
    id: UpgradeId,
    timeout_minutes: u32,
    json: bool,
    output: &mut impl Write,
    diagnostics: &mut impl Write,
) -> Result<Outcome, Report> {
    const POLL: Duration = Duration::from_secs(15);
    let deadline =
        tokio::time::Instant::now() + Duration::from_secs(u64::from(timeout_minutes) * 60);
    let mut seen = HashMap::new();
    let (upgrade, computers, timed_out) = loop {
        let (upgrade, computers) = repo
            .upgrade(id)
            .await
            .map_err(|_| report!("could not read the image upgrade"))?
            .ok_or_else(|| report!("no upgrade {id}"))?;
        report_changes(&upgrade, &computers, &mut seen, diagnostics)?;
        if is_finished(&upgrade, &computers) {
            break (upgrade, computers, false);
        }
        if tokio::time::Instant::now() >= deadline {
            break (upgrade, computers, true);
        }
        tokio::time::sleep_until((tokio::time::Instant::now() + POLL).min(deadline)).await;
    };

    let succeeded = upgrade.state == UpgradeState::Done
        && computers.iter().all(|computer| {
            matches!(
                computer.state,
                ComputerUpgradeState::Upgraded | ComputerUpgradeState::Skipped
            )
        });
    if json {
        write_json(
            output,
            &WaitResult {
                upgrade_id: upgrade.id,
                image: &upgrade.image,
                state: upgrade.state,
                timed_out,
                computers: computers.iter().map(ComputerResult::from).collect(),
            },
        )?;
    } else {
        summary(&upgrade, &computers, output)?;
    }
    output.flush()?;

    if timed_out {
        writeln!(
            diagnostics,
            "the upgrade is still {} after {timeout_minutes} minutes; the control plane carries on",
            upgrade.state
        )?;
    } else if !succeeded {
        writeln!(diagnostics, "the upgrade did not succeed")?;
    }

    Ok(if succeeded {
        Outcome::Success
    } else {
        Outcome::Failure
    })
}

fn write_json(output: &mut impl Write, result: &impl Serialize) -> Result<(), Report> {
    serde_json::to_writer(&mut *output, result)?;
    writeln!(output)?;
    Ok(())
}

#[derive(Serialize)]
struct WaitResult<'a> {
    upgrade_id: UpgradeId,
    image: &'a ImageVersion,
    state: UpgradeState,
    timed_out: bool,
    computers: Vec<ComputerResult<'a>>,
}

#[derive(Serialize)]
struct ComputerResult<'a> {
    computer_id: ComputerId,
    state: ComputerUpgradeState,
    old_image: Option<&'a str>,
    new_image: &'a str,
}

impl<'a> From<&'a ComputerUpgrade> for ComputerResult<'a> {
    fn from(computer: &'a ComputerUpgrade) -> Self {
        Self {
            computer_id: computer.computer_id,
            state: computer.state,
            old_image: computer.old_image.as_ref().map(|image| image.as_str()),
            new_image: computer.new_image.as_str(),
        }
    }
}

fn report_changes(
    upgrade: &ImageUpgrade,
    computers: &[ComputerUpgrade],
    seen: &mut HashMap<Option<ComputerId>, String>,
    diagnostics: &mut impl Write,
) -> std::io::Result<()> {
    let status = format!(
        "upgrade {} {}{}",
        upgrade.image,
        upgrade.state,
        upgrade
            .error
            .as_deref()
            .map(|error| format!(": {error}"))
            .unwrap_or_default()
    );
    let lines = std::iter::once((None, status)).chain(computers.iter().map(|computer| {
        let mut status = line(computer);
        if let Some(error) = &computer.error {
            status.push_str(&format!(" ({error})"));
        }
        (Some(computer.computer_id), status)
    }));
    for (key, line) in lines {
        if seen.get(&key) != Some(&line) {
            writeln!(
                diagnostics,
                "{} {line}",
                chrono::Utc::now().format("%H:%M:%SZ")
            )?;
            seen.insert(key, line);
        }
    }
    Ok(())
}

fn line(computer: &ComputerUpgrade) -> String {
    format!(
        "computer {} {}: {} -> {}",
        computer.computer_id,
        computer.state,
        computer
            .old_image
            .as_ref()
            .map_or("?", |image| image.as_str()),
        computer.new_image.as_str(),
    )
}

fn summary(
    upgrade: &ImageUpgrade,
    computers: &[ComputerUpgrade],
    output: &mut impl Write,
) -> std::io::Result<()> {
    writeln!(
        output,
        "upgrade {} of {}: {}",
        upgrade.id, upgrade.image, upgrade.state
    )?;
    for computer in computers {
        writeln!(output, "  {}", line(computer))?;
    }
    Ok(())
}

#[cfg(test)]
mod test {
    use super::*;
    use clap::{CommandFactory, error::ErrorKind};
    use hosted_runtimes_core::{
        fakes::FakeRepo,
        image_upgrade::{ImageFile, ImageFileName, Sha256, SourceUrl},
    };

    const ID: &str = "00000000-0000-7000-8000-000000000001";
    const WORKFLOW: &str = "https://github.com/example/repo/actions/runs/123";
    const START: &[&str] = &[
        "image-upgrade",
        "start",
        "--environment",
        "dev",
        "--database-url-file",
        "db.url",
        "--manifest",
        "manifest.json",
        "--created-by",
        WORKFLOW,
    ];

    fn manifest() -> Manifest {
        Manifest {
            image: ImageVersion::try_new("macro-box/2026-12-01a").unwrap(),
            sources: [
                ImageFileName::Vmlinux,
                ImageFileName::RootfsExt4,
                ImageFileName::BootArgs,
            ]
            .into_iter()
            .map(|name| ImageSource {
                url: SourceUrl::try_new(&format!("https://example.org/{name}.zst")).unwrap(),
                file: ImageFile {
                    name,
                    sha256: Sha256::try_new(&"b".repeat(64)).unwrap(),
                    bytes: 7,
                },
            })
            .collect(),
        }
    }

    #[test]
    fn parses_typed_arguments_and_global_flags() {
        Cli::command().debug_assert();

        let cli = Cli::try_parse_from(
            ["image-upgrade", "--yes"]
                .into_iter()
                .chain(START.iter().copied().skip(1))
                .chain(["--computers", ID, "--json"]),
        )
        .unwrap();
        assert!(cli.yes && cli.json);
        let Command::Start { start, .. } = cli.command else {
            panic!("expected start");
        };
        assert_eq!(start.computers, [ID.parse::<ComputerId>().unwrap()]);
        assert_eq!(start.created_by.as_str(), WORKFLOW);
        assert_eq!(start.manifest, Path::new("manifest.json"));

        let cli = Cli::try_parse_from([
            "image-upgrade",
            "--json",
            "wait",
            "--env",
            "dev",
            "--database-url-file",
            "db.url",
            "--upgrade-id",
            ID,
            "--yes",
        ])
        .unwrap();
        assert!(cli.yes && cli.json);
        let Command::Wait { upgrade_id, .. } = cli.command else {
            panic!("expected wait");
        };
        assert_eq!(upgrade_id, UpgradeId::new(ID.parse().unwrap()));
    }

    #[test]
    fn rejects_invalid_or_ambiguous_arguments() {
        for (args, kind) in [
            (vec![], ErrorKind::MissingRequiredArgument),
            (vec!["--computers", "bad-id"], ErrorKind::ValueValidation),
            (
                vec!["--every-agent-computer", "--computers", ID],
                ErrorKind::ArgumentConflict,
            ),
        ] {
            let error = Cli::try_parse_from(START.iter().copied().chain(args))
                .err()
                .unwrap();
            assert_eq!(error.kind(), kind);
        }
        for rejected in [
            vec![
                "--environment",
                "prod",
                "--database-url-file",
                "db.url",
                "--upgrade-id",
                ID,
            ],
            vec!["--database-url-file", "db.url", "--upgrade-id", ID],
            vec![
                "--env",
                "dev",
                "--database-url-file",
                "db.url",
                "--upgrade-id",
                "bad-id",
            ],
        ] {
            assert!(
                Cli::try_parse_from(["image-upgrade", "wait"].into_iter().chain(rejected)).is_err()
            );
        }
        let mut wrong_run = START.to_vec();
        *wrong_run.last_mut().unwrap() = "https://github.com/example/repo/actions/runs/no-number";
        wrong_run.push("--every-agent-computer");
        assert!(Cli::try_parse_from(wrong_run).is_err());
    }

    #[test]
    fn confirmation_requires_a_terminal_and_a_complete_affirmative_answer() {
        let cli = Cli::try_parse_from(START.iter().copied().chain(["--computers", ID])).unwrap();
        let Command::Start { start, .. } = cli.command else {
            panic!("expected start");
        };
        let manifest = manifest();

        for (interactive, answer, expected) in [
            (true, "yes\n", true),
            (true, "Y\n", true),
            (true, "no\n", false),
            (true, "\n", false),
            (true, "", false),
            (true, "yes", false),
            (false, "yes\n", false),
        ] {
            let mut input = answer.as_bytes();
            let mut diagnostics = Vec::new();
            let host = "macro-db-dev.example.us-east-1.rds.amazonaws.com";
            assert_eq!(
                confirm(
                    &start,
                    &manifest,
                    host,
                    interactive,
                    &mut input,
                    &mut diagnostics
                )
                .unwrap(),
                expected
            );
            let diagnostics = String::from_utf8(diagnostics).unwrap();
            if interactive {
                for field in [
                    "dev",
                    host,
                    "manifest.json",
                    "macro-box/2026-12-01a",
                    ID,
                    "Start rollout?",
                ] {
                    assert!(diagnostics.contains(field));
                }
            } else {
                assert_eq!(input, answer.as_bytes());
                assert!(diagnostics.contains("--yes"));
            }
        }
    }

    #[tokio::test]
    async fn refuses_before_connecting_and_writes_only_diagnostics() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("db.url");
        std::fs::write(&db, super::database::test::DEV_DSN).unwrap();
        let manifest_path = dir.path().join("manifest.json");
        let image = manifest();
        std::fs::write(
            &manifest_path,
            serde_json::to_vec(
                &serde_json::json!({"image": image.image, "sources": image.sources}),
            )
            .unwrap(),
        )
        .unwrap();

        for interactive in [false, true] {
            let cli = Cli::try_parse_from([
                "image-upgrade",
                "start",
                "--env",
                "dev",
                "--database-url-file",
                db.to_str().unwrap(),
                "--manifest",
                manifest_path.to_str().unwrap(),
                "--created-by",
                WORKFLOW,
                "--every-agent-computer",
                "--json",
            ])
            .unwrap();
            let (mut output, mut diagnostics) = (Vec::new(), Vec::new());
            assert_eq!(
                run(
                    cli,
                    [],
                    interactive,
                    &mut &b""[..],
                    &mut output,
                    &mut diagnostics
                )
                .await,
                Outcome::Refused
            );
            assert!(output.is_empty());
            let diagnostics = String::from_utf8(diagnostics).unwrap();
            assert!(diagnostics.contains("start refused"));
            assert!(!diagnostics.contains("password-placeholder"));
            if interactive {
                assert!(diagnostics.contains("every agent computer"));
            }
        }
    }

    #[tokio::test]
    async fn rejects_ambient_configuration_before_reading_files() {
        let cli = Cli::try_parse_from(
            START
                .iter()
                .copied()
                .chain(["--every-agent-computer", "--yes"]),
        )
        .unwrap();
        let (mut output, mut diagnostics) = (Vec::new(), Vec::new());
        assert_eq!(
            run(
                cli,
                ["DATABASE_URL".into()],
                false,
                &mut &b""[..],
                &mut output,
                &mut diagnostics
            )
            .await,
            Outcome::Failure
        );
        assert!(output.is_empty());
        assert!(
            String::from_utf8(diagnostics)
                .unwrap()
                .contains("unset \"DATABASE_URL\"")
        );
    }

    #[tokio::test]
    async fn dispatches_start_and_wait_through_core_port() {
        for json in [false, true] {
            let repo = FakeRepo::default();
            let cli = Cli::try_parse_from(START.iter().copied().chain(["--every-agent-computer"]))
                .unwrap();
            let Command::Start { start, .. } = cli.command else {
                panic!("expected start");
            };
            let (mut output, mut diagnostics) = (Vec::new(), Vec::new());
            assert_eq!(
                dispatch_start(
                    &repo,
                    start,
                    manifest(),
                    json,
                    &mut output,
                    &mut diagnostics
                )
                .await
                .unwrap(),
                Outcome::Success
            );
            let id = {
                let mut upgrades = repo.image_upgrades.lock().unwrap();
                assert_eq!(upgrades.len(), 1);
                let upgrade = &mut upgrades[0].upgrade;
                assert_eq!(upgrade.created_by, WORKFLOW);
                upgrade.state = UpgradeState::Done;
                upgrade.id
            };
            let expected = if json {
                format!("{{\"upgrade_id\":\"{id}\"}}\n")
            } else {
                format!("{id}\n")
            };
            assert_eq!(output, expected.as_bytes());
            let progress = String::from_utf8(diagnostics).unwrap();
            assert!(progress.contains("staging the image only"));
            assert!(progress.contains(&format!("started image upgrade {id}")));

            output.clear();
            let mut diagnostics = Vec::new();
            assert_eq!(
                wait(&repo, id, 0, json, &mut output, &mut diagnostics)
                    .await
                    .unwrap(),
                Outcome::Success
            );
            assert!(
                String::from_utf8(diagnostics)
                    .unwrap()
                    .contains("macro-box/2026-12-01a done")
            );
            assert_eq!(output.as_slice().lines().count(), 1);
            assert_eq!(output.last(), Some(&b'\n'));
            if json {
                let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
                assert_eq!(report["upgrade_id"], id.to_string());
                assert_eq!(report["state"], "done");
                assert_eq!(report["timed_out"], false);
            } else {
                assert_eq!(
                    output,
                    format!("upgrade {id} of macro-box/2026-12-01a: done\n").as_bytes()
                );
            }
        }
    }

    #[tokio::test]
    async fn wait_writes_failure_details_only_to_stderr() {
        let repo = FakeRepo::default();
        let cli =
            Cli::try_parse_from(START.iter().copied().chain(["--every-agent-computer"])).unwrap();
        let Command::Start { start, .. } = cli.command else {
            panic!("expected start");
        };
        dispatch_start(
            &repo,
            start,
            manifest(),
            false,
            &mut Vec::new(),
            &mut Vec::new(),
        )
        .await
        .unwrap();
        let id = {
            let mut upgrades = repo.image_upgrades.lock().unwrap();
            let upgrade = &mut upgrades[0].upgrade;
            upgrade.state = UpgradeState::Failed;
            upgrade.error = Some("staging failed in the fixture".into());
            upgrade.id
        };

        for json in [false, true] {
            let (mut output, mut diagnostics) = (Vec::new(), Vec::new());
            assert_eq!(
                wait(&repo, id, 0, json, &mut output, &mut diagnostics)
                    .await
                    .unwrap(),
                Outcome::Failure
            );
            assert!(
                !String::from_utf8(output)
                    .unwrap()
                    .contains("staging failed in the fixture")
            );
            assert!(
                String::from_utf8(diagnostics)
                    .unwrap()
                    .contains("staging failed in the fixture")
            );
        }
    }
}
