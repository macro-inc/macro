//! Read and change teammate runtime release channels in one environment's
//! MacroDB: the channels exist only as the rows written here.

use std::path::PathBuf;

use chrono::Utc;
use clap::{Args as ClapArgs, Parser, Subcommand};
use hosted_runtimes::domain::ids::ComputerId;
use hosted_runtimes::domain::ports::ReleaseChannels;
use hosted_runtimes::domain::release_channel::{
    BatchPlan, ChannelName, ChannelSettings, MaxUnavailableMs, NewReleaseChannel, PauseReason,
    ReleaseChannel, ReleaseChannelError, RuntimeMajor,
};
use hosted_runtimes::domain::runtime_release::parse_version;
use hosted_runtimes::outbound::pg::{PgComputerError, PgReleaseChannels};
use rootcause::Report;
use semver::Version;

#[derive(Parser)]
struct Args {
    /// A file holding the database URL.
    #[arg(long)]
    database_url_file: PathBuf,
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
        /// Make the newest release of the major its candidate.
        #[arg(long)]
        follow_newest: bool,
        /// Cumulative percents of its computers per batch.
        #[arg(long, default_value_t = BatchPlan::all_at_once())]
        batches: BatchPlan,
        /// Keep rolling when an update rolls back.
        #[arg(long)]
        no_pause_on_rollback: bool,
        /// The longest one computer may be unavailable.
        #[arg(long)]
        max_unavailable_ms: Option<MaxUnavailableMs>,
        /// Computers without a channel of their own follow it.
        #[arg(long)]
        default: bool,
    },
    /// Change a channel's settings; what is not given stays.
    Edit(Edit),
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

#[derive(ClapArgs)]
struct Edit {
    /// The channel.
    channel: ChannelName,
    /// Make the newest release of the major its candidate.
    #[arg(long)]
    follow_newest: Option<bool>,
    /// Cumulative percents of its computers per batch.
    #[arg(long)]
    batches: Option<BatchPlan>,
    /// Pause it when an update rolls back.
    #[arg(long)]
    pause_on_rollback: Option<bool>,
    /// The longest one computer may be unavailable.
    #[arg(long, conflicts_with = "no_max_unavailable")]
    max_unavailable_ms: Option<MaxUnavailableMs>,
    /// Remove the downtime limit.
    #[arg(long)]
    no_max_unavailable: bool,
    /// Whether computers without a channel of their own follow it.
    #[arg(long)]
    default: Option<bool>,
}

fn parse_release(text: &str) -> Result<Version, String> {
    parse_version(text).map_err(|error| error.to_string())
}

fn describe(channel: &ReleaseChannel) -> String {
    let version = |version: &Option<Version>| {
        version
            .as_ref()
            .map_or_else(|| "none".to_owned(), Version::to_string)
    };
    let max_unavailable = channel
        .settings
        .max_unavailable
        .map_or_else(|| "none".to_owned(), |limit| format!("{limit} ms"));
    let pause = match &channel.pause {
        None => "no".to_owned(),
        Some(pause) => format!("since {} ({})", pause.at, pause.reason),
    };
    format!(
        "{name}{default}\n  major {major}\n  target {target} (set {set_at})\n  candidate {candidate}\n  follow newest {follow}\n  batches {batches}\n  pause on rollback {pause_on_rollback}\n  max unavailable {max_unavailable}\n  paused {pause}",
        name = channel.name,
        default = if channel.settings.is_default {
            " (default)"
        } else {
            ""
        },
        major = channel.major,
        target = version(&channel.target),
        set_at = channel.set_at,
        candidate = version(&channel.candidate),
        follow = channel.settings.follow_newest,
        batches = channel.settings.batches,
        pause_on_rollback = channel.settings.pause_on_rollback,
    )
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
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(url.trim())
        .await?;
    let channels = PgReleaseChannels::new(pool);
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
            follow_newest,
            batches,
            no_pause_on_rollback,
            max_unavailable_ms,
            default,
        } => {
            let created = channels
                .create(
                    NewReleaseChannel {
                        name: channel,
                        major,
                        settings: ChannelSettings {
                            follow_newest,
                            batches,
                            pause_on_rollback: !no_pause_on_rollback,
                            max_unavailable: max_unavailable_ms,
                            is_default: default,
                        },
                    },
                    now,
                )
                .await?;
            println!("Created {}", describe(&created));
        }
        Command::Edit(edit) => {
            let channel =
                channels.get(&edit.channel).await?.ok_or(
                    ReleaseChannelError::<PgComputerError>::NotFound(edit.channel.clone()),
                )?;
            let mut settings = channel.settings.clone();
            if let Some(follow_newest) = edit.follow_newest {
                settings.follow_newest = follow_newest;
            }
            if let Some(batches) = edit.batches {
                settings.batches = batches;
            }
            if let Some(pause_on_rollback) = edit.pause_on_rollback {
                settings.pause_on_rollback = pause_on_rollback;
            }
            if let Some(limit) = edit.max_unavailable_ms {
                settings.max_unavailable = Some(limit);
            }
            if edit.no_max_unavailable {
                settings.max_unavailable = None;
            }
            if let Some(default) = edit.default {
                settings.is_default = default;
            }
            if settings == channel.settings {
                println!("Nothing to change on {}", channel.name);
                return Ok(());
            }
            let edited = channels
                .update_settings(&edit.channel, &settings, now)
                .await?;
            println!("Was {}", describe(&channel));
            println!("Now {}", describe(&edited));
        }
        Command::Pause { channel, reason } => {
            if channels.pause(&channel, &reason, now).await? {
                println!("Paused {channel}: {reason}");
            } else {
                println!("{channel} was already paused; its first reason stays");
            }
        }
        Command::Unpause { channel } => {
            if channels.unpause(&channel, now).await? {
                println!("Unpaused {channel}");
            } else {
                println!("{channel} was not paused");
            }
        }
        Command::Promote { channel, version } => {
            let before = channels.get(&channel).await?;
            let promoted = channels.set_candidate(&channel, &version, now).await?;
            let replaced = before
                .and_then(|before| before.candidate)
                .map_or_else(|| "none".to_owned(), |version| version.to_string());
            println!(
                "{channel}'s candidate is now {version} (was {replaced}); the operator makes it the target"
            );
            println!("{}", describe(&promoted));
        }
        Command::Pin {
            computer,
            channel,
            default: _,
        } => {
            let previous = channels
                .set_computer_channel(computer, channel.as_ref())
                .await?;
            let name = |channel: Option<ChannelName>| {
                channel.map_or_else(|| "the default channel".to_owned(), |name| name.to_string())
            };
            println!(
                "Computer {computer} now follows {} (was {})",
                name(channel),
                name(previous)
            );
        }
    }
    Ok(())
}
