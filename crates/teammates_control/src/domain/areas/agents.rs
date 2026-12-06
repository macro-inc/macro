//! The `agents` area: list, show, create and remove on the owner's behalf,
//! and restart agent teammates. Its command, outcome and handler are
//! `team_agents`' ([`team_agents::domain::agent_admin`]).

pub use team_agents::domain::agent_admin::{
    AgentCommand, AgentCommandKind, AgentDetail, AgentOutcome, AgentRead, AgentRef, AgentSummary,
    AgentsOf, CreatedAgent, CreationPlan, CreationReason, ExpectedAgent, MailboxState, RemovalPlan,
    RemovalReason,
};
