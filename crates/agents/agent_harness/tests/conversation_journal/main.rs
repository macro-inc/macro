//! The harness service over the Postgres conversation turn journal and
//! session repository: the database-backed service tests, kept beside the
//! adapters they need rather than in the core.

mod conversations;
mod external_replies;
mod support;

use agent_fold_core::service::FoldedMessageService;
use agent_harness::domain::error::HarnessError;
use agent_harness::domain::model::{
    AgentKind, CommandOutcome, DeliverAction, HarnessCommand, HarnessDefaults, OpenSession,
    ReplyOutcome, SessionDefaults,
};
use agent_harness::domain::ports::NoPeers;
use agent_harness::domain::runtime_registry::RuntimeRegistry;
use agent_harness::domain::service::AgentHarnessService;
use agent_harness::testing::bench::*;
use agent_harness::testing::helpers::agent::FakeAgent;
use agent_harness::testing::helpers::announcer::AnnouncerMock;
use agent_harness::testing::helpers::containers::{ContainerMock, MockContainerManager};
use agent_harness::testing::helpers::egress::EgressProvisionerMock;
use agent_harness::testing::helpers::notifier::NotifierMock;
use agent_runtime_protocol_core::action::{AgentAction, AgentActionId};
use agent_session::testing::RecordingLifecyclePublisher;
use agent_session_core::error::AgentSessionError;
use agent_session_core::events::AgentSessionLifecycleEvent;
use agent_session_core::model::{AgentSessionId, ReplicaId};
use agent_session_core::ports::{
    AgentSessionRepo as _, ControlEvent, NoOpAgentSessionNameGenerator, NoOpRealtime,
    NoOpTurnObserver, SessionOpener as _,
};
use agent_session_core::service::AgentSessionService as _;
use agent_session_core::service::AgentSessionServiceImpl;
use bot_id::BotId;
use messages_core::models::MessageParent;
use std::sync::Arc;
