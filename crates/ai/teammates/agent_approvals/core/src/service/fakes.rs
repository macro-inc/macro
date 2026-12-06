//! In-memory fakes of the approval ports, shared with agent_approvals_inbound's
//! route tests (feature `test-utils`).

#![allow(missing_docs)]

use super::*;
use crate::ports::{ApprovalEvent, ApprovalEventKind};
use agent_approval_events::{AgentApprovalDanger, AgentApprovalScreenshot};
use macro_user_id::cowlike::CowLike;
use std::sync::Mutex;

pub const CHANNEL: Uuid = Uuid::from_u128(0xc4a);
pub const TEAM: Uuid = Uuid::from_u128(0x7e);
pub const AGENT: &str = "macro|agent@example.test";
pub const OWNER: &str = "macro|owner@example.test";
pub const TEAMMATE: &str = "macro|teammate@example.test";
pub const OUTSIDER: &str = "macro|outsider@example.test";

pub fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

#[derive(Default)]
pub struct Fakes {
    pub requests: Mutex<Vec<StoredApprovalRequest>>,
    pub events: Mutex<Vec<(ApprovalEventKind, Uuid)>>,
    pub delivered: Mutex<Vec<Uuid>>,
    pub participants: Mutex<Vec<String>>,
    pub admitted: Mutex<bool>,
    pub now: Mutex<DateTime<Utc>>,
}

struct Repository(Arc<Fakes>);
struct Agents(Arc<Fakes>);
struct Channels(Arc<Fakes>);
struct Sink;

#[async_trait::async_trait]
impl ApprovalRepository for Repository {
    async fn open(&self, request: NewApprovalRequest) -> Result<ApprovalOpened, ApprovalError> {
        let now = *self.0.now.lock().unwrap();
        let mut requests = self.0.requests.lock().unwrap();
        let same_ask = |stored: &StoredApprovalRequest| {
            stored.agent.as_ref() == request.agent.as_ref()
                && stored.channel == request.channel
                && stored.danger == request.danger
                && stored.purpose == request.purpose
                && stored.status == ApprovalStatus::Open
        };
        for stored in requests.iter_mut() {
            if same_ask(stored) && stored.expires_at <= now {
                stored.status = ApprovalStatus::Expired;
            }
        }
        if let Some(existing) = requests.iter().find(|stored| same_ask(stored)) {
            return Ok(ApprovalOpened::Existing(existing.clone()));
        }
        let stored = StoredApprovalRequest {
            id: request.id,
            team: request.team,
            agent: request.agent,
            channel: request.channel,
            danger: request.danger,
            purpose: request.purpose,
            screenshot: request.screenshot,
            addressed_to: request.addressed_to,
            status: ApprovalStatus::Open,
            answered_by: None,
            answered_at: None,
            created_at: now,
            expires_at: request.expires_at,
            used_at: None,
        };
        requests.push(stored.clone());
        self.0
            .events
            .lock()
            .unwrap()
            .push((ApprovalEventKind::Created, stored.id));
        Ok(ApprovalOpened::Created(stored))
    }

    async fn request(&self, id: Uuid) -> Result<Option<StoredApprovalRequest>, ApprovalError> {
        Ok(self
            .0
            .requests
            .lock()
            .unwrap()
            .iter()
            .find(|stored| stored.id == id)
            .cloned())
    }

    async fn answer(
        &self,
        id: Uuid,
        answer: Answer,
        answered_by: &MacroUserIdStr<'static>,
    ) -> Result<Option<StoredApprovalRequest>, ApprovalError> {
        let now = *self.0.now.lock().unwrap();
        let mut requests = self.0.requests.lock().unwrap();
        let Some(stored) = requests
            .iter_mut()
            .find(|stored| stored.id == id && stored.status == ApprovalStatus::Open)
            .filter(|stored| stored.expires_at > now)
        else {
            return Ok(None);
        };
        stored.status = answer.into();
        stored.answered_by = Some(answered_by.clone());
        stored.answered_at = Some(now);
        self.0
            .events
            .lock()
            .unwrap()
            .push((ApprovalEventKind::Answered, id));
        Ok(Some(stored.clone()))
    }

    async fn mark_used(
        &self,
        id: Uuid,
        danger: AgentApprovalDanger,
    ) -> Result<Option<StoredApprovalRequest>, ApprovalError> {
        let now = *self.0.now.lock().unwrap();
        let mut requests = self.0.requests.lock().unwrap();
        let Some(stored) = requests.iter_mut().find(|stored| {
            stored.id == id
                && stored.status == ApprovalStatus::Approved
                && stored.used_at.is_none()
                && stored.expires_at > now
                && stored.danger == danger
        }) else {
            return Ok(None);
        };
        stored.used_at = Some(now);
        Ok(Some(stored.clone()))
    }

    async fn undelivered_events(&self) -> Result<Vec<ApprovalEvent>, ApprovalError> {
        let delivered = self.0.delivered.lock().unwrap().clone();
        let requests = self.0.requests.lock().unwrap().clone();
        Ok(self
            .0
            .events
            .lock()
            .unwrap()
            .iter()
            .enumerate()
            .filter(|(index, _)| !delivered.contains(&Uuid::from_u128(*index as u128)))
            .map(|(index, (kind, request))| ApprovalEvent {
                id: Uuid::from_u128(index as u128),
                kind: *kind,
                request: requests
                    .iter()
                    .find(|stored| stored.id == *request)
                    .unwrap()
                    .clone(),
            })
            .collect())
    }

    async fn event_delivered(&self, id: Uuid) -> Result<(), ApprovalError> {
        self.0.delivered.lock().unwrap().push(id);
        Ok(())
    }

    async fn defer_event(&self, _id: Uuid) -> Result<(), ApprovalError> {
        Ok(())
    }
}

#[async_trait::async_trait]
impl ApprovalAgents for Agents {
    async fn resolve(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<ApprovalAgent>, ApprovalError> {
        if !*self.0.admitted.lock().unwrap() || user_id.as_ref() != AGENT {
            return Ok(None);
        }
        Ok(Some(ApprovalAgent {
            agent_user_id: user(AGENT),
            team_id: TEAM,
            responsible_human: user(OWNER),
        }))
    }
}

#[async_trait::async_trait]
impl ApprovalChannels for Channels {
    async fn participants(
        &self,
        channel: Uuid,
        users: &[MacroUserIdStr<'static>],
    ) -> Result<Vec<MacroUserIdStr<'static>>, ApprovalError> {
        if channel != CHANNEL {
            return Ok(vec![]);
        }
        let participants = self.0.participants.lock().unwrap();
        Ok(users
            .iter()
            .filter(|user| participants.iter().any(|seen| seen == user.as_ref()))
            .cloned()
            .collect())
    }
}

#[async_trait::async_trait]
impl ApprovalEventSink for Sink {
    async fn deliver(&self, _event: &ApprovalEvent) -> Result<(), ApprovalError> {
        Ok(())
    }
}

pub fn start() -> DateTime<Utc> {
    "2026-12-04T12:00:00Z".parse().unwrap()
}

pub fn service() -> (AgentApprovalService, Arc<Fakes>) {
    let fakes = Arc::new(Fakes::default());
    *fakes.admitted.lock().unwrap() = true;
    *fakes.now.lock().unwrap() = start();
    *fakes.participants.lock().unwrap() = vec![AGENT.into(), OWNER.into(), TEAMMATE.into()];
    let clock_fakes = fakes.clone();
    let service = AgentApprovalService {
        repository: Arc::new(Repository(fakes.clone())),
        agents: Arc::new(Agents(fakes.clone())),
        channels: Arc::new(Channels(fakes.clone())),
        events: Arc::new(Sink),
        clock: Arc::new(move || *clock_fakes.now.lock().unwrap()),
    };
    (service, fakes)
}

pub fn body(danger: AgentApprovalDanger, addressed_to: Vec<String>) -> ApprovalRequestBody {
    ApprovalRequestBody {
        channel_id: CHANNEL,
        danger,
        purpose: "  Pay the $40 invoice from Example Hosting?  ".into(),
        screenshot: Some(AgentApprovalScreenshot {
            file_id: "file-1".into(),
            width: 1280,
            height: 800,
        }),
        addressed_to,
    }
}
