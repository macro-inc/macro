//! `teammates_admin channels`: teammate runtime release channels, through
//! agent_harness_service's internal `/internal/release-channels` routes. The
//! service holds the database and the release catalog, and checks every
//! version against the catalog, so the operator needs only the
//! environment's internal API key.
//!
//! A command that changes what computers run (`set-candidate`,
//! `set-target`, `promote`, `resume`, `edit`, `pin`) goes ahead only once
//! the operator types the channel's name or the computer's id.

use std::time::Duration;

use hosted_runtimes::domain::ids::ComputerId;
use hosted_runtimes::inbound::operator_router::{
    ChangedView, ChannelView, CreateRequest, EditRequest, PauseRequest, PinRequest, PinView,
    SettingsView, VersionRequest,
};

use crate::confirm;
use crate::harness::Harness;

/// Each call is one short transaction, after a catalog read for a version.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

const ROUTES: &str = "/internal/release-channels";

#[derive(Debug, clap::Subcommand)]
pub enum ChannelCommand {
    /// Every channel: its major, target, candidate, batches and pause.
    List,
    /// One channel.
    Show { channel: String },
    /// Create a channel with no target or candidate. Nothing rolls until
    /// `set-candidate` or `set-target`.
    Create {
        channel: String,
        /// The runtime major it rolls; fixed for the channel's life.
        #[arg(long)]
        major: u64,
        /// Cumulative percent of the channel's computers per batch, ending
        /// at 100 (e.g. `10,50,100`).
        #[arg(long, value_delimiter = ',', default_value = "100")]
        batches: Vec<u8>,
        /// Leave the channel rolling when an update rolls back.
        #[arg(long)]
        keep_rolling_on_rollback: bool,
        /// Make it the channel of computers pinned to none.
        #[arg(long)]
        default: bool,
        /// Roll each newer release of the channel's major as it is released.
        #[arg(long)]
        follow_newest: bool,
    },
    /// Change a channel's settings; what is not given stays. Refused when
    /// someone changed them since this command read them.
    Edit {
        channel: String,
        #[arg(long, value_delimiter = ',')]
        batches: Option<Vec<u8>>,
        /// Pause the channel when an update rolls back.
        #[arg(long)]
        pause_on_rollback: Option<bool>,
        /// Whether it is the channel of computers pinned to none.
        #[arg(long)]
        default: Option<bool>,
        /// Whether it rolls each newer release of its major as it is released.
        #[arg(long)]
        follow_newest: Option<bool>,
    },
    /// Roll a released version of the channel's major in batches; it
    /// becomes the target once every computer runs it.
    SetCandidate { channel: String, version: String },
    /// Make a released version of the channel's major the target at once
    /// (a rollback, say), dropping the candidate.
    SetTarget { channel: String, version: String },
    /// Make the channel's candidate its target now, without waiting for the
    /// rollout.
    Promote { channel: String },
    /// Stop the channel's rollout.
    Pause {
        channel: String,
        #[arg(long)]
        reason: String,
    },
    /// Let a paused channel roll again.
    Resume { channel: String },
    /// Pin a computer to a channel, or with `--default` return it to the
    /// default channel.
    Pin {
        computer: ComputerId,
        #[arg(long, required_unless_present = "default", conflicts_with = "default")]
        channel: Option<String>,
        #[arg(long)]
        default: bool,
    },
}

/// Run one `channels` subcommand.
pub async fn run(
    command: ChannelCommand,
    env: macro_service_urls::macro_env::Environment,
) -> Result<(), rootcause::Report> {
    let harness = Harness::new(REQUEST_TIMEOUT, env)?;
    match command {
        ChannelCommand::List => {
            let channels: Vec<ChannelView> = harness.get(ROUTES).await?;
            if channels.is_empty() {
                println!("no channels: nothing rolls");
            }
            for channel in &channels {
                print_channel(channel);
            }
        }
        ChannelCommand::Show { channel } => {
            print_channel(&harness.get(&format!("{ROUTES}/{channel}")).await?);
        }
        ChannelCommand::Create {
            channel,
            major,
            batches,
            keep_rolling_on_rollback,
            default,
            follow_newest,
        } => {
            let created: ChannelView = harness
                .post(
                    ROUTES,
                    Some(&CreateRequest {
                        name: channel,
                        major,
                        settings: SettingsView {
                            batches,
                            pause_on_rollback: !keep_rolling_on_rollback,
                            is_default: default,
                            follow_newest,
                        },
                    }),
                )
                .await?;
            print_channel(&created);
        }
        ChannelCommand::Edit {
            channel,
            batches,
            pause_on_rollback,
            default,
            follow_newest,
        } => {
            let shown: ChannelView = harness.get(&format!("{ROUTES}/{channel}")).await?;
            let read = shown.settings;
            let settings = SettingsView {
                batches: batches.unwrap_or_else(|| read.batches.clone()),
                pause_on_rollback: pause_on_rollback.unwrap_or(read.pause_on_rollback),
                is_default: default.unwrap_or(read.is_default),
                follow_newest: follow_newest.unwrap_or(read.follow_newest),
            };
            confirm::typed(
                &format!(
                    "Change {channel}'s settings from {} to {}",
                    describe(&read),
                    describe(&settings)
                ),
                &channel,
            )?;
            let edited: ChannelView = harness
                .put(
                    &format!("{ROUTES}/{channel}/settings"),
                    &EditRequest { read, settings },
                )
                .await?;
            print_channel(&edited);
        }
        ChannelCommand::SetCandidate { channel, version } => {
            confirm::typed(&format!("Roll {version} on {channel}"), &channel)?;
            let rolling: ChannelView = harness
                .put(
                    &format!("{ROUTES}/{channel}/candidate"),
                    &VersionRequest { version },
                )
                .await?;
            print_channel(&rolling);
        }
        ChannelCommand::SetTarget { channel, version } => {
            confirm::typed(
                &format!("Make {version} {channel}'s target now, dropping its candidate"),
                &channel,
            )?;
            let set: ChannelView = harness
                .put(
                    &format!("{ROUTES}/{channel}/target"),
                    &VersionRequest { version },
                )
                .await?;
            print_channel(&set);
        }
        ChannelCommand::Promote { channel } => {
            let shown: ChannelView = harness.get(&format!("{ROUTES}/{channel}")).await?;
            let Some(version) = shown.candidate else {
                return Err(rootcause::report!("{channel} has no candidate"));
            };
            confirm::typed(
                &format!("Make {channel}'s candidate {version} its target now"),
                &channel,
            )?;
            let promoted: ChangedView = harness
                .post(
                    &format!("{ROUTES}/{channel}/promote"),
                    Some(&VersionRequest { version }),
                )
                .await?;
            report(
                promoted,
                "promoted",
                "not promoted: the channel is paused or its candidate changed",
            );
        }
        ChannelCommand::Pause { channel, reason } => {
            let paused: ChangedView = harness
                .post(
                    &format!("{ROUTES}/{channel}/pause"),
                    Some(&PauseRequest { reason }),
                )
                .await?;
            report(
                paused,
                "paused",
                "already paused: it keeps its first reason",
            );
        }
        ChannelCommand::Resume { channel } => {
            confirm::typed(&format!("Let {channel} roll again"), &channel)?;
            let resumed: ChangedView = harness
                .post(&format!("{ROUTES}/{channel}/resume"), None::<&()>)
                .await?;
            report(resumed, "resumed", "it was not paused");
        }
        ChannelCommand::Pin {
            computer,
            channel,
            default: _,
        } => {
            let id = computer.to_string();
            let to = channel
                .clone()
                .unwrap_or_else(|| "the default channel".to_owned());
            confirm::typed(&format!("Move computer {id} to {to}"), &id)?;
            let pinned: PinView = harness
                .put(&format!("{ROUTES}/computers/{id}"), &PinRequest { channel })
                .await?;
            println!(
                "computer {id}: {} -> {to}",
                pinned.previous.as_deref().unwrap_or("the default channel")
            );
        }
    }
    Ok(())
}

fn report(answer: ChangedView, done: &str, unchanged: &str) {
    println!("{}", if answer.changed { done } else { unchanged });
}

fn describe(settings: &SettingsView) -> String {
    let batches = settings
        .batches
        .iter()
        .map(|percent| format!("{percent}%"))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "batches {batches}, {}{}{}",
        if settings.pause_on_rollback {
            "pause on rollback"
        } else {
            "keep rolling on rollback"
        },
        if settings.is_default { ", default" } else { "" },
        if settings.follow_newest {
            ", follows the newest release"
        } else {
            ""
        }
    )
}

fn print_channel(channel: &ChannelView) {
    println!(
        "{} (major {}): target {}, candidate {}; {}",
        channel.name,
        channel.major,
        channel.target.as_deref().unwrap_or("none"),
        channel.candidate.as_deref().unwrap_or("none"),
        describe(&channel.settings)
    );
    if let Some(pause) = &channel.pause {
        println!("  paused at {}: {}", pause.at, pause.reason);
    } else if let Some(resumed) = channel.resumed_at {
        println!("  resumed at {resumed}");
    }
}
