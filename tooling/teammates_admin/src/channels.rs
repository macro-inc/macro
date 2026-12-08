//! `teammates_admin channels`: teammate runtime release channels, through
//! agent_harness_service's internal `/internal/release-channels` routes. The
//! service holds the database and the release catalog, and checks every
//! version against the catalog, so the operator needs only the
//! environment's internal API key.
//!
//! Writes require confirmation with the channel name or computer ID.

use std::time::Duration;

use hosted_runtimes_core::ids::ComputerId;
use hosted_runtimes_core::release_channel::{BatchPlan, ChannelName, PauseReason, RuntimeMajor};
use hosted_runtimes_inbound::operator_router::{
    ChangedView, ChannelView, CreateRequest, EditRequest, PauseRequest, PinRequest, PinView,
    SettingsView, VersionRequest,
};
use semver::Version;

use crate::cli::{Context, Outcome};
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
    Show { channel: ChannelName },
    /// Create a channel with no target or candidate. Nothing rolls until
    /// `set-candidate` or `set-target`.
    Create {
        channel: ChannelName,
        /// The runtime major it rolls; fixed for the channel's life.
        #[arg(long)]
        major: RuntimeMajor,
        /// Cumulative percent of the channel's computers per batch, ending
        /// at 100 (e.g. `10,50,100`).
        #[arg(long, default_value = "100")]
        batches: BatchPlan,
        /// Leave the channel rolling when an update rolls back.
        #[arg(long)]
        keep_rolling_on_rollback: bool,
        /// Make it the channel of computers pinned to none.
        #[arg(long)]
        default: bool,
        /// Roll each newer release of the channel's major as it is released.
        #[arg(long)]
        follow_newest: bool,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Change a channel's settings; what is not given stays. Refused when
    /// someone changed them since this command read them.
    Edit {
        channel: ChannelName,
        #[arg(long)]
        batches: Option<BatchPlan>,
        /// Pause the channel when an update rolls back.
        #[arg(long)]
        pause_on_rollback: Option<bool>,
        /// Whether it is the channel of computers pinned to none.
        #[arg(long)]
        default: Option<bool>,
        /// Whether it rolls each newer release of its major as it is released.
        #[arg(long)]
        follow_newest: Option<bool>,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Roll a released version of the channel's major in batches; it
    /// becomes the target once every computer runs it.
    SetCandidate {
        channel: ChannelName,
        version: Version,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Make a released version of the channel's major the target at once
    /// (a rollback, say), dropping the candidate.
    SetTarget {
        channel: ChannelName,
        version: Version,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Make the channel's candidate its target now, without waiting for the
    /// rollout.
    Promote {
        channel: ChannelName,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Stop the channel's rollout.
    Pause {
        channel: ChannelName,
        #[arg(long)]
        reason: PauseReason,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Let a paused channel roll again.
    Resume {
        channel: ChannelName,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Pin a computer to a channel, or with `--default` return it to the
    /// default channel.
    Pin {
        computer: ComputerId,
        #[arg(long, required_unless_present = "default", conflicts_with = "default")]
        channel: Option<ChannelName>,
        #[arg(long)]
        default: bool,
        /// Skip the typed confirmation.
        #[arg(long)]
        yes: bool,
    },
}

/// Run one `channels` subcommand.
pub async fn run(command: ChannelCommand, context: Context) -> Outcome {
    let harness = Harness::new(REQUEST_TIMEOUT, context.env)?;
    match command {
        ChannelCommand::List => {
            let channels: Vec<ChannelView> = harness.get(ROUTES).await?;
            context.print(&channels, |channels| {
                if channels.is_empty() {
                    "no channels: nothing rolls".to_owned()
                } else {
                    channels
                        .iter()
                        .map(channel_line)
                        .collect::<Vec<_>>()
                        .join("\n")
                }
            })
        }
        ChannelCommand::Show { channel } => {
            let shown: ChannelView = harness.get(&format!("{ROUTES}/{channel}")).await?;
            context.print(&shown, channel_line)
        }
        ChannelCommand::Create {
            channel,
            major,
            batches,
            keep_rolling_on_rollback,
            default,
            follow_newest,
            yes,
        } => {
            let settings = SettingsView {
                batches: batches.into(),
                pause_on_rollback: !keep_rolling_on_rollback,
                is_default: default,
                follow_newest,
            };
            confirm::confirmed(
                context.env,
                yes,
                &format!(
                    "Create channel {channel} for runtime major {major}: {}",
                    describe(&settings)
                ),
                channel.as_str(),
            )?;
            let created: ChannelView = harness
                .post(
                    ROUTES,
                    Some(&CreateRequest {
                        name: channel.to_string(),
                        major: u64::from(major.get()),
                        settings,
                    }),
                )
                .await?;
            context.print(&created, channel_line)
        }
        ChannelCommand::Edit {
            channel,
            batches,
            pause_on_rollback,
            default,
            follow_newest,
            yes,
        } => {
            confirm::require_terminal(yes)?;
            let shown: ChannelView = harness.get(&format!("{ROUTES}/{channel}")).await?;
            let read = shown.settings;
            let settings = SettingsView {
                batches: batches.map_or_else(|| read.batches.clone(), Into::into),
                pause_on_rollback: pause_on_rollback.unwrap_or(read.pause_on_rollback),
                is_default: default.unwrap_or(read.is_default),
                follow_newest: follow_newest.unwrap_or(read.follow_newest),
            };
            confirm::confirmed(
                context.env,
                yes,
                &format!(
                    "Change {channel}'s settings from {} to {}",
                    describe(&read),
                    describe(&settings)
                ),
                channel.as_str(),
            )?;
            let edited: ChannelView = harness
                .put(
                    &format!("{ROUTES}/{channel}/settings"),
                    &EditRequest { read, settings },
                )
                .await?;
            context.print(&edited, channel_line)
        }
        ChannelCommand::SetCandidate {
            channel,
            version,
            yes,
        } => {
            confirm::confirmed(
                context.env,
                yes,
                &format!("Roll {version} on {channel}"),
                channel.as_str(),
            )?;
            let rolling: ChannelView = harness
                .put(
                    &format!("{ROUTES}/{channel}/candidate"),
                    &VersionRequest {
                        version: version.to_string(),
                    },
                )
                .await?;
            context.print(&rolling, channel_line)
        }
        ChannelCommand::SetTarget {
            channel,
            version,
            yes,
        } => {
            confirm::confirmed(
                context.env,
                yes,
                &format!("Make {version} {channel}'s target now, dropping its candidate"),
                channel.as_str(),
            )?;
            let set: ChannelView = harness
                .put(
                    &format!("{ROUTES}/{channel}/target"),
                    &VersionRequest {
                        version: version.to_string(),
                    },
                )
                .await?;
            context.print(&set, channel_line)
        }
        ChannelCommand::Promote { channel, yes } => {
            confirm::require_terminal(yes)?;
            let shown: ChannelView = harness.get(&format!("{ROUTES}/{channel}")).await?;
            let Some(version) = shown.candidate else {
                return Err(crate::cli::Failure::failed(format!(
                    "{channel} has no candidate"
                )));
            };
            confirm::confirmed(
                context.env,
                yes,
                &format!("Make {channel}'s candidate {version} its target now"),
                channel.as_str(),
            )?;
            let promoted: ChangedView = harness
                .post(
                    &format!("{ROUTES}/{channel}/promote"),
                    Some(&VersionRequest { version }),
                )
                .await?;
            report(
                context,
                promoted,
                "promoted",
                "not promoted: the channel is paused or its candidate changed",
            )
        }
        ChannelCommand::Pause {
            channel,
            reason,
            yes,
        } => {
            confirm::confirmed(
                context.env,
                yes,
                &format!("Pause rollout on {channel}"),
                channel.as_str(),
            )?;
            let paused: ChangedView = harness
                .post(
                    &format!("{ROUTES}/{channel}/pause"),
                    Some(&PauseRequest {
                        reason: reason.into(),
                    }),
                )
                .await?;
            report(
                context,
                paused,
                "paused",
                "already paused: it keeps its first reason",
            )
        }
        ChannelCommand::Resume { channel, yes } => {
            confirm::confirmed(
                context.env,
                yes,
                &format!("Let {channel} roll again"),
                channel.as_str(),
            )?;
            let resumed: ChangedView = harness
                .post(&format!("{ROUTES}/{channel}/resume"), None::<&()>)
                .await?;
            report(context, resumed, "resumed", "it was not paused")
        }
        ChannelCommand::Pin {
            computer,
            channel,
            default: _,
            yes,
        } => {
            let id = computer.to_string();
            let to = channel
                .as_ref()
                .map_or_else(|| "the default channel".to_owned(), ToString::to_string);
            confirm::confirmed(
                context.env,
                yes,
                &format!("Move computer {id} to {to}"),
                &id,
            )?;
            let pinned: PinView = harness
                .put(
                    &format!("{ROUTES}/computers/{id}"),
                    &PinRequest {
                        channel: channel.map(|channel| channel.to_string()),
                    },
                )
                .await?;
            context.print(&pinned, |pinned| {
                format!(
                    "computer {id}: {} -> {to}",
                    pinned.previous.as_deref().unwrap_or("the default channel")
                )
            })
        }
    }
}

fn report(context: Context, answer: ChangedView, done: &str, unchanged: &str) -> Outcome {
    context.print(&answer, |answer| {
        if answer.changed { done } else { unchanged }.to_owned()
    })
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

fn channel_line(channel: &ChannelView) -> String {
    let mut line = format!(
        "{} (major {}): target {}, candidate {}; {}",
        channel.name,
        channel.major,
        channel.target.as_deref().unwrap_or("none"),
        channel.candidate.as_deref().unwrap_or("none"),
        describe(&channel.settings)
    );
    if let Some(pause) = &channel.pause {
        line.push_str(&format!("\n  paused at {}: {}", pause.at, pause.reason));
    } else if let Some(resumed) = channel.resumed_at {
        line.push_str(&format!("\n  resumed at {resumed}"));
    }
    line
}
