//! Entity module containing all seed CLI entity subcommands.

pub mod channel;
pub mod channel_message;
pub mod document;
pub mod email;
pub mod gmail;
pub mod scenario;
pub mod user;

use clap::Subcommand;

use crate::config::SeedCliContext;
use crate::core::target::ScenarioGuard;

/// Top-level entity subcommands for the seed CLI.
#[derive(Debug, Subcommand)]
pub enum EntityCommand {
    /// Manage user seed data
    User(user::UserArgs),
    /// Manage channel seed data
    Channel(channel::ChannelArgs),
    /// Manage channel message seed data
    ChannelMessage(channel_message::ChannelMessageArgs),
    /// Document commands
    Document(document::DocumentArgs),
    /// Manage email seed data
    Email(email::EmailArgs),
    /// Seed real Gmail test mailboxes via the Gmail API
    Gmail(gmail::GmailArgs),
    /// Apply predefined seed scenarios
    Scenario(scenario::ScenarioArgs),
}

impl EntityCommand {
    /// Extra scenario-level opt-in guard required before mutating the local stack.
    pub fn scenario_guard(&self) -> ScenarioGuard {
        match self {
            EntityCommand::Scenario(args) => args.scenario_guard(),
            EntityCommand::User(_)
            | EntityCommand::Channel(_)
            | EntityCommand::ChannelMessage(_)
            | EntityCommand::Document(_)
            | EntityCommand::Email(_)
            | EntityCommand::Gmail(_) => ScenarioGuard::None,
        }
    }

    /// Human description of the database/service mutation, or `None` for read-only / offline commands.
    pub fn mutation_action(&self) -> Option<String> {
        match self {
            EntityCommand::User(args) => Some(args.mutation_action()),
            EntityCommand::Channel(args) => Some(args.mutation_action()),
            EntityCommand::ChannelMessage(args) => Some(args.mutation_action()),
            EntityCommand::Document(args) => Some(args.mutation_action()),
            EntityCommand::Email(args) => args.mutation_action(),
            EntityCommand::Gmail(_) => None,
            EntityCommand::Scenario(args) => args.mutation_action(),
        }
    }

    /// Execute commands that only read/write local files without touching the stack.
    pub fn try_execute_offline(&self) -> Option<anyhow::Result<()>> {
        match self {
            EntityCommand::Email(email::EmailArgs {
                command: email::EmailCommand::BulkGenerate(args),
            }) => Some(email::bulk_generate(args)),
            EntityCommand::Scenario(scenario::ScenarioArgs {
                command: scenario::ScenarioCommand::Matrix(args),
            }) if args.expected_only => Some(scenario::matrix_expected_only(args)),
            _ => None,
        }
    }

    /// Run destructive pre-connection setup (e.g. `scenario apply --force`
    /// dropping and re-migrating the database) before the pool opens.
    pub async fn pre_connect(&self, database_url: &str) -> anyhow::Result<()> {
        match self {
            EntityCommand::Scenario(args) => args.pre_connect(database_url).await,
            EntityCommand::User(_)
            | EntityCommand::Channel(_)
            | EntityCommand::ChannelMessage(_)
            | EntityCommand::Document(_)
            | EntityCommand::Email(_)
            | EntityCommand::Gmail(_) => Ok(()),
        }
    }

    /// Execute the entity command.
    pub async fn execute(self, ctx: SeedCliContext) -> anyhow::Result<()> {
        match self {
            EntityCommand::User(args) => args.execute(ctx).await,
            EntityCommand::Channel(args) => args.execute(ctx).await,
            EntityCommand::ChannelMessage(args) => args.execute(ctx).await,
            EntityCommand::Document(args) => args.execute(ctx).await,
            EntityCommand::Email(args) => args.execute(ctx).await,
            EntityCommand::Gmail(args) => args.execute().await,
            EntityCommand::Scenario(args) => args.execute(ctx).await,
        }
    }
}
