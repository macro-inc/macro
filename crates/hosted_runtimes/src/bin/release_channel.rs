//! Read and change teammate runtime release channels, with the guest image
//! each names, in one environment's MacroDB: the channels exist only as the
//! rows written here.

use std::path::PathBuf;

use chrono::Utc;
use clap::{Args as ClapArgs, Parser, Subcommand};
use hosted_runtimes::domain::ids::ComputerId;
use hosted_runtimes::domain::operator::channel_images::set_image_target;
use hosted_runtimes::domain::ports::ReleaseChannels;
use hosted_runtimes::domain::release_channel::{
    BatchPlan, ChannelName, ChannelSettings, MaxUnavailableMs, NewReleaseChannel, PauseReason,
    ReleaseChannel, ReleaseChannelError, RuntimeMajor,
};
use hosted_runtimes::domain::runtime_release::parse_version;
use hosted_runtimes::outbound::pg::{PgComputerError, PgReleaseChannels};
use hosted_runtimes::outbound::runtime_release_catalog::S3RuntimeReleaseCatalog;
use rootcause::Report;
use semver::Version;
use url::Url;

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
    },
    /// Make an image release the channel's image candidate; it becomes the
    /// image target once every admitting host has staged it.
    PromoteImage {
        /// The channel.
        channel: ChannelName,
        /// An image release, major.minor.patch.
        #[arg(value_parser = parse_release)]
        version: Version,
    },
    /// Make a released image the channel's image target at once, for an
    /// environment's first image or as a break-glass: it waits for no host to
    /// stage it. Checked against the image catalog; `--actor` and the time
    /// are stored on the channel (`show` prints them).
    SetImage {
        /// The channel.
        channel: ChannelName,
        /// An image release, major.minor.patch.
        #[arg(value_parser = parse_release)]
        version: Version,
        /// Who sets it, stored on the channel.
        #[arg(long)]
        actor: String,
        /// The bucket holding the image catalog (`TEAMMATE_RUNTIME_BUCKET`).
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
    /// Make the newest release of the major, and the newest image baking
    /// that major, its candidates.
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

/// Where the URL points, without its credentials: `host:port/database`.
fn database_target(url: &str) -> Result<String, url::ParseError> {
    let url = Url::parse(url)?;
    let host = url.host_str().unwrap_or("(no host)");
    let port = url
        .port()
        .map_or_else(String::new, |port| format!(":{port}"));
    Ok(format!("{host}{port}{}", url.path()))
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
    let image_set = channel.image_target_set.as_ref().map_or_else(
        || "by promotion".to_owned(),
        |set| format!("by hand by {} at {}", set.by, set.at),
    );
    format!(
        "{name}\n  major {major}\n  target {target} (set {set_at})\n  candidate {candidate}\n  image {image} (set {image_set})\n  image candidate {image_candidate}\n{settings}\n  paused {pause}",
        name = channel.name,
        major = channel.major,
        target = version_text(channel.target.as_ref()),
        set_at = channel.set_at,
        candidate = version_text(channel.candidate.as_ref()),
        image = version_text(channel.image_target.as_ref()),
        image_candidate = version_text(channel.image_candidate.as_ref()),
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
    macro_entrypoint::MacroEntrypoint::default().init();
    // Print refusals (an unknown channel, a second default) as sentences.
    run(Args::parse())
        .await
        .map_err(|error| rootcause::report!("{error}"))
}

async fn run(args: Args) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let url = std::fs::read_to_string(args.database_url_file)?;
    let url = url.trim();
    let target = database_target(url)?;
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(url)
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
            let edited = channels
                .update_settings(&channel, &edited_settings, now)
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
        Command::Promote { channel, version } => {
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
            let plan = format!(
                "Make {version} {channel}'s candidate (was {}); the operator makes it the target.\n\
                 {version} is not checked against the release catalog: check it is released first.",
                version_text(stored.candidate.as_ref())
            );
            confirm(&target, yes, &plan)?;
            let promoted = channels.set_candidate(&channel, &version, now).await?;
            println!("{}", describe(&promoted));
        }
        Command::PromoteImage { channel, version } => {
            let stored =
                channels.get(&channel).await?.ok_or(
                    ReleaseChannelError::<PgComputerError>::NotFound(channel.clone()),
                )?;
            if stored.settings.follow_newest {
                return Err(format!(
                    "{channel} follows the newest image, which would replace a promoted candidate: \
                     set --follow-newest=false with edit first, or let the operator choose the candidate"
                )
                .into());
            }
            let plan = format!(
                "Make image {version} {channel}'s image candidate (was {}); hosts stage it and the \
                 operator makes it the image target once every admitting host holds it.\n\
                 {version} is not checked against the image catalog: check it is released, with a \
                 teammate runtime of major {}, first.",
                version_text(stored.image_candidate.as_ref()),
                stored.major,
            );
            confirm(&target, yes, &plan)?;
            let promoted = channels
                .set_image_candidate(&channel, &version, now)
                .await?;
            println!("{}", describe(&promoted));
        }
        Command::SetImage {
            channel,
            version,
            actor,
            catalog_bucket,
        } => {
            let stored =
                channels.get(&channel).await?.ok_or(
                    ReleaseChannelError::<PgComputerError>::NotFound(channel.clone()),
                )?;
            let plan = format!(
                "Make image {version} {channel}'s image target now (was {}), as {actor}. New \
                 computers on {channel} are created from it; a host that has not staged it yet \
                 refuses them until the channel image pass stages it.",
                version_text(stored.image_target.as_ref()),
            );
            confirm(&target, yes, &plan)?;
            let catalog = S3RuntimeReleaseCatalog::from_client(
                macro_aws_config::s3_client().await,
                catalog_bucket,
            );
            let set =
                set_image_target(&channels, &catalog, &channel, &version, &actor, now).await?;
            println!("{}", describe(&set));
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
