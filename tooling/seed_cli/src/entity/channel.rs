//! Channel entity commands for seeding channel data.

#[cfg(test)]
mod test;

use std::path::{Path, PathBuf};

use anyhow::Context;
use channels_core::models::ChannelType;
use clap::{Args, Subcommand, ValueEnum};
use comms_db_client::channels::create_channel::CreateChannelOptions;
use comms_db_client::channels::seed_channel::SeedChannelOptions;
use macro_user_id::user_id::MacroUserIdStr;
use serde::Deserialize;
use uuid::Uuid;

use crate::config::SeedCliContext;
use crate::inbound::parse_macro_user_id;

/// Arguments for the `channel` entity subcommand.
#[derive(Debug, Args)]
pub struct ChannelArgs {
    /// The action to perform on channels
    #[command(subcommand)]
    pub command: ChannelCommand,
}

/// Available commands for the channel entity.
#[derive(Debug, Subcommand)]
pub enum ChannelCommand {
    /// Create a single channel
    Create(CreateArgs),
    /// Seed channels from a fixed JSON file with pre-defined UUIDs
    Seed(SeedArgs),
}

/// Arguments for seeding channels from a JSON file.
#[derive(Debug, Args)]
pub struct SeedArgs {
    /// The user ID to set as channel owner and append to participants
    #[arg(long, value_parser = parse_macro_user_id)]
    pub user_id: MacroUserIdStr<'static>,
    /// Path to the JSON file containing channels to seed (defaults to seed/channels.json)
    #[arg(long)]
    pub file_path: Option<PathBuf>,
}

/// A row in the seed JSON file.
#[derive(Debug, Deserialize)]
struct SeedChannelRow {
    /// Pre-defined channel UUID.
    channel_id: Uuid,
    /// Channel name (optional).
    channel_name: Option<String>,
    /// Channel type.
    channel_type: ChannelType,
    /// List of participant user IDs.
    #[serde(default)]
    participants: Vec<String>,
}

/// CLI-friendly channel type enum with kebab-case values.
#[derive(Debug, Clone, ValueEnum)]
pub enum CliChannelType {
    /// Public channel
    Public,
    /// Private channel
    Private,
    /// Direct message channel
    DirectMessage,
}

impl From<CliChannelType> for ChannelType {
    fn from(value: CliChannelType) -> Self {
        match value {
            CliChannelType::Public => ChannelType::Public,
            CliChannelType::Private => ChannelType::Private,
            CliChannelType::DirectMessage => ChannelType::DirectMessage,
        }
    }
}

/// Arguments for creating a single channel.
#[derive(Debug, Args)]
pub struct CreateArgs {
    /// The name of the channel (optional)
    #[arg(long)]
    pub channel_name: Option<String>,
    /// The user ID of the channel owner
    #[arg(long, value_parser = parse_macro_user_id)]
    pub channel_owner: MacroUserIdStr<'static>,
    /// The type of channel to create
    #[arg(long)]
    pub channel_type: CliChannelType,
    /// Comma-delimited list of member user IDs
    #[arg(long, value_delimiter = ',', value_parser = parse_macro_user_id)]
    pub channel_members: Vec<MacroUserIdStr<'static>>,
}

impl ChannelArgs {
    /// Human description of this mutation for interactive confirmation prompts.
    pub fn mutation_action(&self) -> String {
        match &self.command {
            ChannelCommand::Create(args) => {
                format!("create channel owned by {}", args.channel_owner)
            }
            ChannelCommand::Seed(args) => format!("seed channels for {}", args.user_id),
        }
    }

    /// Execute the channel command.
    pub async fn execute(self, ctx: SeedCliContext) -> anyhow::Result<()> {
        match self.command {
            ChannelCommand::Create(args) => create(args, ctx).await,
            ChannelCommand::Seed(args) => seed(args, ctx).await,
        }
    }
}

#[tracing::instrument(skip(ctx), err)]
async fn create(args: CreateArgs, ctx: SeedCliContext) -> anyhow::Result<()> {
    tracing::info!("creating channel");

    let options = CreateChannelOptions {
        name: args.channel_name,
        owner_id: args.channel_owner.as_ref().to_owned(),
        channel_type: args.channel_type.into(),
        org_id: None,
        participants: args
            .channel_members
            .iter()
            .map(|member| member.as_ref().to_owned())
            .collect(),
        team_id: None,
    };

    let channel_id = ctx.db.create_channel(options).await?;
    println!("Created channel with id {channel_id}");

    Ok(())
}

#[tracing::instrument(skip(ctx), err)]
async fn seed(args: SeedArgs, ctx: SeedCliContext) -> anyhow::Result<()> {
    let path = args
        .file_path
        .clone()
        .unwrap_or_else(|| PathBuf::from("seed/channels.json"));
    seed_from_file_ref(&args, &ctx, &path).await
}

#[cfg(test)]
async fn seed_from_file(args: SeedArgs, ctx: SeedCliContext, path: &Path) -> anyhow::Result<()> {
    seed_from_file_ref(&args, &ctx, path).await
}

pub(crate) async fn seed_from_file_ref(
    args: &SeedArgs,
    ctx: &SeedCliContext,
    path: &Path,
) -> anyhow::Result<()> {
    tracing::info!("seeding channels");

    let content = std::fs::read_to_string(path)
        .with_context(|| format!("failed to read json file: {}", path.display()))?;

    let rows: Vec<SeedChannelRow> =
        serde_json::from_str(&content).context("failed to parse json")?;

    if rows.is_empty() {
        anyhow::bail!("no channels found in json file");
    }

    println!("Found {} channels to seed", rows.len());

    let mut created = 0;
    let mut failed = 0;
    let owner_id = args.user_id.as_ref().to_owned();

    for row in rows {
        let channel_label = row
            .channel_name
            .as_deref()
            .map_or_else(|| format!("{:?}", row.channel_type), str::to_string);

        let mut participants = row.participants;
        if !participants.contains(&owner_id) {
            participants.push(owner_id.clone());
        }

        let options = SeedChannelOptions {
            channel_id: row.channel_id,
            name: row.channel_name,
            owner_id: owner_id.clone(),
            channel_type: row.channel_type,
            org_id: None,
            participants,
            team_id: None,
        };

        match ctx.db.seed_channel(options).await {
            Ok(channel_id) => {
                println!("Seeded channel {channel_label} with id {channel_id}");
                created += 1;
            }
            Err(e) => {
                tracing::error!(error=?e, channel = channel_label, "failed to seed channel");
                eprintln!("Failed to seed channel {channel_label}: {e}");
                failed += 1;
            }
        }
    }

    println!("\nSeed complete: {created} created, {failed} failed");

    Ok(())
}
