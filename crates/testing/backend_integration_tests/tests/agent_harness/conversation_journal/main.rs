//! The harness service over the Postgres conversation turn journal and
//! session repository: the database-backed service tests, kept beside the
//! adapters they need rather than in the core.

mod conversations;
mod external_replies;
mod support;

use agent_fold_core::service::FoldedMessageService;
use agent_harness_core::error::HarnessError;
use agent_harness_core::ports::NoPeers;
use agent_harness_core::runtime_registry::RuntimeRegistry;
use agent_harness_core::service::AgentHarnessService;
use agent_harness_core::testing::bench::*;
use agent_harness_core::testing::helpers::agent::FakeAgent;
use agent_harness_core::testing::helpers::announcer::AnnouncerMock;
use agent_harness_core::testing::helpers::egress::EgressProvisionerMock;
use agent_harness_core::testing::helpers::notifier::NotifierMock;
use agent_runtime_protocol_core::action::{AgentAction, AgentActionId};
use agent_session_core::error::AgentSessionError;
use agent_session_core::events::AgentSessionLifecycleEvent;
use agent_session_core::model::{AgentSessionId, ReplicaId};
use agent_session_core::ports::{
    AgentSessionRepo as _, ControlEvent, NoOpAgentSessionNameGenerator, NoOpRealtime,
    NoOpTurnObserver, SessionOpener as _,
};
use agent_session_core::service::AgentSessionService as _;
use agent_session_core::service::AgentSessionServiceImpl;
use agent_session_core::testing::RecordingLifecyclePublisher;
use bot_id::BotId;
use messages_core::models::MessageParent;
use std::sync::Arc;
use {
    agent_harness_core::model::AgentKind, agent_harness_core::model::CommandOutcome,
    agent_harness_core::model::DeliverAction, agent_harness_core::model::HarnessCommand,
    agent_harness_core::model::HarnessDefaults, agent_harness_core::model::OpenSession,
    agent_harness_core::model::ReplyOutcome, agent_harness_core::model::SessionDefaults,
};
use {
    agent_harness_core::testing::helpers::containers::ContainerMock,
    agent_harness_core::testing::helpers::containers::MockContainerManager,
};
