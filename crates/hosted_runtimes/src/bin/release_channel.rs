//! Read and change teammate runtime release channels in one environment's
//! MacroDB: the channels exist only as the rows written here.

use std::path::PathBuf;

use chrono::Utc;
use clap::{Args as ClapArgs, Parser, Subcommand};
use hosted_runtimes::domain::ids::ComputerId;
use hosted_runtimes::domain::ports::ReleaseChannels;
use hosted_runtimes::domain::release_channel::{
    BatchPlan, ChannelName, ChannelSettings, MaxUnavailableMs, NewReleaseChannel, PauseReason,
    ReleaseChannel, ReleaseChannelError, RuntimeMajor, check_promotable,
};
use hosted_runtimes::domain::runtime_release::parse_version;
use hosted_runtimes::outbound::pg::{PgComputerError, PgReleaseChannels};
use hosted_runtimes::outbound::runtime_release_catalog::S3RuntimeReleaseCatalog;
use rootcause::Report;
use semver::Version;
use sqlx::postgres::PgConnectOptions;

#[derive(Parser)]
struct Args {
    /// A file holding the database URL.
    #[arg(long)]
    database_url_file: PathBuf,
    /// Write the change; without it a write only prints its plan and fails.
    #[arg(long, global = true)]
    yes: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Every channel.
    List,
    /// One channel.
    Show {
        /// The channel.
        channel: ChannelName,
    },
    /// Create a channel, with no target until a release is promoted to it.
    Create {
        /// The channel.
        channel: ChannelName,
        /// The runtime major it tracks; fixed for its life.
        #[arg(long)]
        major: RuntimeMajor,
        #[command(flatten)]
        settings: SettingsArgs,
    },
    /// Change a channel's settings; what is not given stays.
    Edit {
        /// The channel.
        channel: ChannelName,
        #[command(flatten)]
        settings: SettingsArgs,
    },
    /// Stop updates on a channel.
    Pause {
        /// The channel.
        channel: ChannelName,
        /// Why, for whoever unpauses it.
        #[arg(long)]
        reason: PauseReason,
    },
    /// Resume updates on a channel.
    Unpause {
        /// The channel.
        channel: ChannelName,
    },
    /// Make a release the channel's candidate; the operator rolls it out.
    Promote {
        /// The channel.
        channel: ChannelName,
        /// A release of the channel's major.
        #[arg(value_parser = parse_release)]
        version: Version,
        /// The bucket the Teammate runtime release workflow publishes
        /// release records to (`agent-runtime-bundles/releases/`), checked
        /// for the release first.
        #[arg(long)]
        catalog_bucket: String,
    },
    /// Pin a computer to a channel, or return it to the default channel.
    Pin {
        /// The computer.
        computer: ComputerId,
        /// The channel to pin it to.
        #[arg(required_unless_present = "default", conflicts_with = "default")]
        channel: Option<ChannelName>,
        /// Follow the default channel.
        #[arg(long)]
        default: bool,
    },
}

/// Channel settings, the same for `create` (from the defaults) and `edit`
/// (from the stored ones). A bare boolean flag means true;
/// `--flag=false` turns it off.
#[derive(ClapArgs)]
struct SettingsArgs {
    /// Make the newest release of the major its candidate.
    #[arg(long, num_args = 0..=1, require_equals = true, default_missing_value = "true")]
    follow_newest: Option<bool>,
    /// Cumulative percents of its computers per batch, such as 1,10,50,100.
    #[arg(long)]
    batches: Option<BatchPlan>,
    /// Pause it when an update rolls back (on by default).
    #[arg(long, num_args = 0..=1, require_equals = true, default_missing_value = "true")]
    pause_on_rollback: Option<bool>,
    /// The longest one computer may be unavailable.
    #[arg(long, conflicts_with = "no_max_unavailable")]
    max_unavailable_ms: Option<MaxUnavailableMs>,
    /// Remove the downtime limit.
    #[arg(long)]
    no_max_unavailable: bool,
    /// Computers without a channel of their own follow it.
    #[arg(long, num_args = 0..=1, require_equals = true, default_missing_value = "true")]
    default: Option<bool>,
}

impl SettingsArgs {
    /// `settings` with what was given replaced.
    fn apply(&self, mut settings: ChannelSettings) -> ChannelSettings {
        if let Some(follow_newest) = self.follow_newest {
            settings.follow_newest = follow_newest;
        }
        if let Some(batches) = &self.batches {
            settings.batches = batches.clone();
        }
        if let Some(pause_on_rollback) = self.pause_on_rollback {
            settings.pause_on_rollback = pause_on_rollback;
        }
        if let Some(limit) = self.max_unavailable_ms {
            settings.max_unavailable = Some(limit);
        }
        if self.no_max_unavailable {
            settings.max_unavailable = None;
        }
        if let Some(default) = self.default {
            settings.is_default = default;
        }
        settings
    }
}

fn parse_release(text: &str) -> Result<Version, String> {
    parse_version(text).map_err(|error| error.to_string())
}

/// Where the connection goes, without its credentials: `host:port/database`,
/// read from the parsed options the pool connects with, so a `host=` or
/// `dbname=` query parameter shows as the target it is.
fn database_target(options: &PgConnectOptions) -> String {
    let database = options.get_database().unwrap_or("(default database)");
    // A socket directory replaces the host: the pool connects through it.
    match options.get_socket() {
        Some(socket) => format!(
            "{}/.s.PGSQL.{}/{database}",
            socket.display(),
            options.get_port()
        ),
        None => format!("{}:{}/{database}", options.get_host(), options.get_port()),
    }
}

fn version_text(version: Option<&Version>) -> String {
    version.map_or_else(|| "none".to_owned(), Version::to_string)
}

fn describe_settings(settings: &ChannelSettings) -> String {
    let max_unavailable = settings
        .max_unavailable
        .map_or_else(|| "none".to_owned(), |limit| format!("{limit} ms"));
    format!(
        "  default {default}\n  follow newest {follow}\n  batches {batches}\n  pause on rollback {pause_on_rollback}\n  max unavailable {max_unavailable}",
        default = settings.is_default,
        follow = settings.follow_newest,
        batches = settings.batches,
        pause_on_rollback = settings.pause_on_rollback,
    )
}

fn describe(channel: &ReleaseChannel) -> String {
    let pause = match &channel.pause {
        None => "no".to_owned(),
        Some(pause) => {
            let paged = pause
                .notified_at
                .map_or_else(|| "not paged yet".to_owned(), |at| format!("paged {at}"));
            format!("since {} ({}), {paged}", pause.at, pause.reason)
        }
    };
    format!(
        "{name}\n  major {major}\n  target {target} (set {set_at})\n  candidate {candidate}\n{settings}\n  paused {pause}",
        name = channel.name,
        major = channel.major,
        target = version_text(channel.target.as_ref()),
        set_at = channel.set_at,
        candidate = version_text(channel.candidate.as_ref()),
        settings = describe_settings(&channel.settings),
    )
}

/// Print where a write goes and what it does; without `--yes`, stop there.
fn confirm(target: &str, yes: bool, plan: &str) -> Result<(), String> {
    println!("Database: {target}");
    println!("{plan}");
    if yes {
        Ok(())
    } else {
        Err("nothing was written: pass --yes to make this change".to_owned())
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Report> {
    // Print refusals (an unknown channel, a second default) as sentences.
    run(Args::parse())
        .await
        .map_err(|error| rootcause::report!("{error}"))
}

async fn run(args: Args) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let url = std::fs::read_to_string(args.database_url_file)?;
    // Parse once: the plan shows, and the pool connects to, the same target.
    let options: PgConnectOptions = url.trim().parse()?;
    let target = database_target(&options);
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await?;
    let channels = PgReleaseChannels::new(pool);
    let yes = args.yes;
    let now = Utc::now();
    match args.command {
        Command::List => {
            let listed = channels.list().await?;
            if listed.is_empty() {
                println!("No release channels: no teammate runtime rolls out");
            }
            for channel in listed {
                println!("{}", describe(&channel));
            }
        }
        Command::Show { channel } => {
            let found = channels
                .get(&channel)
                .await?
                .ok_or(ReleaseChannelError::<PgComputerError>::NotFound(channel))?;
            println!("{}", describe(&found));
        }
        Command::Create {
            channel,
            major,
            settings,
        } => {
            let settings = settings.apply(ChannelSettings::default());
            let plan = format!(
                "Create release channel {channel}\n  major {major}\n{}",
                describe_settings(&settings)
            );
            confirm(&target, yes, &plan)?;
            let created = channels
                .create(
                    NewReleaseChannel {
                        name: channel,
                        major,
                        settings,
                    },
                    now,
                )
                .await?;
            println!("Created {}", describe(&created));
        }
        Command::Edit { channel, settings } => {
            let stored =
                channels.get(&channel).await?.ok_or(
                    ReleaseChannelError::<PgComputerError>::NotFound(channel.clone()),
                )?;
            let edited_settings = settings.apply(stored.settings.clone());
            if edited_settings == stored.settings {
                println!("Nothing to change on {channel}");
                return Ok(());
            }
            let plan = format!(
                "Change {channel}'s settings from\n{}\nto\n{}",
                describe_settings(&stored.settings),
                describe_settings(&edited_settings)
            );
            confirm(&target, yes, &plan)?;
            // Written only while the settings are still the ones shown, so
            // a concurrent edit is refused rather than undone.
            let edited = channels
                .update_settings(&channel, &stored.settings, &edited_settings, now)
                .await?;
            println!("Now {}", describe(&edited));
        }
        Command::Pause { channel, reason } => {
            confirm(&target, yes, &format!("Pause {channel}: {reason}"))?;
            if channels.pause(&channel, &reason, now).await? {
                println!("Paused {channel}");
            } else {
                println!("{channel} was already paused; its first reason stays");
            }
        }
        Command::Unpause { channel } => {
            confirm(&target, yes, &format!("Unpause {channel}"))?;
            if channels.unpause(&channel, now).await? {
                println!("Unpaused {channel}");
            } else {
                println!("{channel} was not paused");
            }
        }
        Command::Promote {
            channel,
            version,
            catalog_bucket,
        } => {
            let stored =
                channels.get(&channel).await?.ok_or(
                    ReleaseChannelError::<PgComputerError>::NotFound(channel.clone()),
                )?;
            if stored.settings.follow_newest {
                return Err(format!(
                    "{channel} follows the newest release, which would replace a promoted candidate: \
                     set --follow-newest=false with edit first, or let the operator choose the candidate"
                )
                .into());
            }
            let catalog = S3RuntimeReleaseCatalog::in_configured_region(catalog_bucket).await;
            check_promotable(&catalog, &stored, &version).await?;
            let plan = format!(
                "Make {version} {channel}'s candidate (was {}); the operator makes it the target.\n\
                 {version} is a release of major {} in the release catalog.",
                version_text(stored.candidate.as_ref()),
                stored.major
            );
            confirm(&target, yes, &plan)?;
            let promoted = channels.set_candidate(&channel, &version, now).await?;
            println!("{}", describe(&promoted));
        }
        Command::Pin {
            computer,
            channel,
            default: _,
        } => {
            let name = |channel: Option<&ChannelName>| {
                channel.map_or_else(|| "the default channel".to_owned(), ChannelName::to_string)
            };
            confirm(
                &target,
                yes,
                &format!("Make computer {computer} follow {}", name(channel.as_ref())),
            )?;
            let previous = channels
                .set_computer_channel(computer, channel.as_ref())
                .await?;
            println!(
                "Computer {computer} now follows {} (was {})",
                name(channel.as_ref()),
                name(previous.as_ref())
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn the_target_is_where_the_query_parameters_point() {
        let options: PgConnectOptions =
            "postgres://user:secret@dev-db:5433/macro?host=prod-db&dbname=macro_prod"
                .parse()
                .unwrap();

        assert_eq!(database_target(&options), "prod-db:5433/macro_prod");
    }

    #[test]
    fn a_socket_directory_is_the_target() {
        let options: PgConnectOptions = "postgres://user:secret@dev-db/macro?host=/run/postgresql"
            .parse()
            .unwrap();

        assert_eq!(
            database_target(&options),
            "/run/postgresql/.s.PGSQL.5432/macro"
        );
    }

    #[test]
    fn the_target_has_no_credentials() {
        let options: PgConnectOptions = "postgres://user:secret@dev-db/macro".parse().unwrap();

        assert_eq!(database_target(&options), "dev-db:5432/macro");
    }
}
